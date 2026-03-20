use std::{
    iter::zip,
    num::{NonZeroU32, NonZeroUsize},
    sync::{
        mpsc::{channel, Receiver, Sender},
        Arc,
    },
    thread,
};

use itertools::{Itertools, Position};

use crate::{
    consts::BOARD_WIDTH,
    game_engine::{
        board::Board,
        partition::{
            BoardVec, ChildIndexArray, ParitionedContainer, PartitionedArray, PartitionedSlice,
            PartitionedSliceMut,
        },
        transposition::TranspositionTable,
        tree::{BoardIndex, Children, IndexPrimitive, Layer, PlayerTurn},
    },
};

type PseudoBoardIndex = BoardIndex;

#[derive(Debug, Clone)]
struct ThreadId {
    id: u8,
}

impl ThreadId {
    pub fn as_usize(&self) -> usize {
        self.id as usize
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
enum FutureThreadOffset {
    /// If the thread has already finished, this will be the offset for its children
    Finalized(IndexPrimitive),
    /// If the thread isn't yet done yet and we don't know its offset
    Unfinalized,
}

pub fn generate_layer(layer: &mut Layer, thread_count: NonZeroUsize) -> Layer {
    assert!(!layer.children.is_generated());
    let thread_count = thread_count.get();

    let next_turn = layer.player_turn.next();

    // The order we initialize the following arrays/vectors is meant to limit fragmentation after clean-up
    // We start with the arrays that will stick around the longest
    //   child_indices_pseudo_indices eventually will become the parent layer's boards_children array
    // Then an array that will be eventually shrunk in size
    //   child_boards is initialized at a bigger size than it will need (most of the time)
    // Finally any arrays that will be discarded/deallocated
    //   child_indices_thread_ids is used for helping to turn PseudoBoardIndexes into BoardIndexes, but doesn't
    //   need to stick around

    // This uses PseudoBoardIndexes rather than true BoardIndexes because we don't know
    // what the final index for each child in the child_boards array will be until after
    // computation is finished and a thread is copying its data into the child_boards array.
    let mut child_indices_pseudo_indices = ChildIndexArray::new(None, layer.boards.len());

    // Overallocating here saves us having to dynamically reallocate as we learn the true
    // size of the child board array.
    // Each parent board could lead to up to BOARD_WIDRTH child boards
    let mut child_boards = BoardVec::new_from(0, layer.boards.len() * BOARD_WIDTH);
    let mut child_boards_used = 0; // The true length of child_boards

    let mut child_indices_thread_ids =
        PartitionedArray::<BOARD_WIDTH, _>::new(None, layer.boards.len());

    // Each thread will take up a certain amount of space in the child_boards array, but this
    // amount isn't known at compile time. It can only be determined by figuring out how
    // many children the thread's parent boards have (minus any duplicates due to transposition).
    // This vector of future thread offsets will be where we record each threads starting position
    // in the child boards array.
    let mut thread_offsets = vec![FutureThreadOffset::Unfinalized; thread_count];

    // We use scope so that we can distribute out mutable slices into child_boards and child_indices
    // but then have the parent thread regain mutable access to the underlying data once the child
    // threads finish
    thread::scope(|s| {
        let (sender, receiver) = channel();

        // First we spawn the initial threads and divide up the parent boards between them
        spawn_children(
            s,
            &layer,
            thread_count,
            next_turn,
            child_indices_pseudo_indices.as_slice_mut(),
            child_indices_thread_ids.as_slice_mut(),
            sender,
        );

        // Now that the threads are processing we wait for them to finish generation.
        handle_generation_completion(
            thread_count,
            receiver,
            &mut thread_offsets,
            &mut child_boards_used,
            child_boards.as_slice_mut(),
        );
    });

    // Now that all the different threads have copied their data into child_indices and child_boards all
    // that's left is clean-up from the parent thread.
    // This process involves finalizing the FutureBoardIndexes, and also trimming down child_boards
    // to be its final size.

    finalize_layer(
        layer,
        next_turn,
        thread_offsets,
        child_boards_used,
        child_boards,
        child_indices_pseudo_indices,
        child_indices_thread_ids,
    )
}

fn spawn_children<'scope, 'env>(
    s: &'scope thread::Scope<'scope, 'env>,
    parent: &'scope Layer,
    thread_count: usize,
    next_turn: PlayerTurn,
    mut child_indices_pointer: PartitionedSliceMut<'scope, BOARD_WIDTH, Option<PseudoBoardIndex>>,
    mut child_thread_ids_pointer: PartitionedSliceMut<'scope, BOARD_WIDTH, Option<ThreadId>>,
    sender: Sender<InitialGenerationComplete<'scope>>,
) {
    // This transposition table is for FutureBoardIndexes for the same reason that the child_indices
    // array is of FutureBoardIndexes
    let table = Arc::new(TranspositionTable::new());

    let parent_boards_per_thread = parent.boards.len() / thread_count;
    let mut parent_boards_pointer = parent.boards.as_slice();

    for (pos, i) in (0..thread_count).with_position() {
        let thread_id = ThreadId { id: i as u8 };

        // How many parent boards this thread will handle
        let len = if pos == Position::Last {
            // For the last thread include all remaining boards
            parent_boards_pointer.len()
        } else {
            parent_boards_per_thread
        };

        // Collecting the slices of the underlying data that we know the size of
        let parent_boards_slice;
        (parent_boards_slice, parent_boards_pointer) = parent_boards_pointer.split_at(len);

        let child_indices_slice;
        (child_indices_slice, child_indices_pointer) = child_indices_pointer.split_at_mut(len);

        let child_thread_ids_slice;
        (child_thread_ids_slice, child_thread_ids_pointer) =
            child_thread_ids_pointer.split_at_mut(len);

        // Cloning references to shared data
        let table = Arc::clone(&table);
        let sender = sender.clone();

        s.spawn(move || {
            generate_partial_layer(
                thread_id,
                parent_boards_slice,
                child_indices_slice,
                child_thread_ids_slice,
                table,
                next_turn,
                sender,
            )
        });
    }
}

fn handle_generation_completion<'scope>(
    thread_count: usize,
    receiver: Receiver<InitialGenerationComplete<'scope>>,
    thread_offsets: &'scope mut Vec<FutureThreadOffset>,
    child_boards_used: &'scope mut usize,
    mut child_boards_pointer: PartitionedSliceMut<'scope, BOARD_WIDTH, u8>,
) {
    for _ in 0..thread_count {
        // When they finish generation they won't immediately close.
        // First they'll notify the main thread they're done and request access to a mutable
        // slice of child_boards equal to the number of boards they generated.
        let InitialGenerationComplete {
            id,
            boards_generated,
            allocation_response_sender,
        } = receiver
            .recv()
            .expect("Every thread sends exactly one message on this channel");

        // Splitting off the mutable slice for the thread and sending it back.
        thread_offsets[id.as_usize()] = FutureThreadOffset::Finalized(*child_boards_used as u32);

        let allocated_boards;
        (allocated_boards, child_boards_pointer) =
            child_boards_pointer.split_at_mut(boards_generated);
        *child_boards_used += boards_generated;

        allocation_response_sender
            .send(AllocationResponse { allocated_boards })
            .expect("Every thread waits for a response on the oneshot it creates");

        // Now the processed thread has everything it needs to finish copying its data over.
    }
}

fn finalize_layer(
    parent: &mut Layer,
    next_turn: PlayerTurn,
    thread_offsets: Vec<FutureThreadOffset>,
    child_boards_used: usize,
    child_boards: BoardVec,
    mut child_indices_pseudo_indices: ChildIndexArray,
    child_indices_thread_ids: PartitionedArray<BOARD_WIDTH, Option<ThreadId>>,
) -> Layer {
    // Confirming the FutureThreadOffsets are finalized
    let thread_offsets = thread_offsets
        .into_iter()
        .map(|future_offset| match future_offset {
            FutureThreadOffset::Finalized(offset) => offset,
            FutureThreadOffset::Unfinalized => {
                panic!("There are still unfinalized thread offsets")
            }
        })
        .collect_vec();

    // Finalizing the child_indices_pseudo_indices array in place
    for (child_indices, thread_ids) in zip(
        child_indices_pseudo_indices.iter_mut(),
        child_indices_thread_ids.iter(),
    ) {
        for (index, thread_id) in zip(child_indices, thread_ids) {
            *index = index.map(|pseudo_index| {
                let thread_id = thread_id.as_ref().expect(
                    "If a PseudoBoardIndex is populated, it is paired with a populated ThreadId",
                );

                pseudo_index
                    .checked_add(thread_offsets[thread_id.as_usize()])
                    .unwrap()
            });
        }
    }

    // Update the parent layer and construct the new Layer
    parent.children = Children::Generated(child_indices_pseudo_indices);

    #[cfg(debug_assertions)]
    {
        // We've copied over all of the boards as expected
        for (index, board) in child_boards.iter().enumerate() {
            if index < child_boards_used {
                assert_ne!(board, &[0; BOARD_WIDTH]);
            } else {
                assert_eq!(board, &[0; BOARD_WIDTH]);
            }
        }
    }

    Layer {
        boards: child_boards.trim_to_len(child_boards_used),
        children: Children::Ungenerated,
        player_turn: next_turn,
    }
}

fn generate_partial_layer<'data>(
    id: ThreadId,
    parent_boards_slice: PartitionedSlice<'data, BOARD_WIDTH, u8>,
    mut child_indices_slice: PartitionedSliceMut<'data, BOARD_WIDTH, Option<PseudoBoardIndex>>,
    mut child_thread_ids_slice: PartitionedSliceMut<'data, BOARD_WIDTH, Option<ThreadId>>,
    table: Arc<TranspositionTable<(ThreadId, PseudoBoardIndex)>>,
    next_turn: PlayerTurn,
    sender: Sender<InitialGenerationComplete<'data>>, // This lifetime could be problematic. It might be a different lifetime from parent_board_slice
) {
    // All three partitioned slices should have the same length, one partition per parent board
    assert_eq!(child_indices_slice.len(), child_thread_ids_slice.len());
    assert_eq!(parent_boards_slice.len(), child_indices_slice.len());

    let mut child_boards = BoardVec::new();

    // Doing the actual data generation
    for (parent_board, (child_index, child_thread_id)) in zip(
        parent_boards_slice.iter(),
        zip(
            child_indices_slice.iter_mut(),
            child_thread_ids_slice.iter_mut(),
        ),
    ) {
        let board = Board::new(parent_board);
        if board.has_winner() {
            continue;
        }

        // For each column of the parent, generate a child and record its PseudoBoardIndex in child_indices_slice
        for column in 0..BOARD_WIDTH {
            if let Some(child) = board.drop_piece(next_turn, column) {
                let (transposed_id, transposed_index) = table.get_or_insert_with(&child, || {
                    child_boards.push(child);

                    // BoardIndexes are 1 + the underlying index
                    (
                        id.clone(),
                        NonZeroU32::new(child_boards.len() as u32).unwrap(),
                    )
                });

                child_index[column] = Some(transposed_index);
                child_thread_id[column] = Some(transposed_id);
            }
        }
    }

    // Now that we've generated all the child that our parent boards have, we can record them in the true child_boards vec
    let (one_sender, one_response) = oneshot::channel();

    sender
        .send(InitialGenerationComplete {
            id,
            boards_generated: child_boards.len(),
            allocation_response_sender: one_sender,
        })
        .expect("The main thread waits for each child thread to send a response on this channel");

    let AllocationResponse {
        mut allocated_boards,
    } = one_response
        .recv()
        .expect("The parent thread uses the channel we send it");

    assert_eq!(allocated_boards.len(), child_boards.len());

    for (true_board, generated_board) in zip(allocated_boards.iter_mut(), child_boards.iter()) {
        *true_board = *generated_board;
    }
}

struct InitialGenerationComplete<'scope> {
    pub id: ThreadId,
    pub boards_generated: usize,
    pub allocation_response_sender: oneshot::Sender<AllocationResponse<'scope>>,
}

struct AllocationResponse<'scope> {
    pub allocated_boards: PartitionedSliceMut<'scope, BOARD_WIDTH, u8>,
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;

    use crate::game_engine::{
        board::Board,
        layer_generator::generate_layer,
        partition::{BoardArray, ParitionedContainer},
        tree::{Children, Layer, PlayerTurn},
    };

    #[test]
    fn layer_generator() {
        let starting_generation = BoardArray::new(1, 1);
        let mut layer_one = Layer {
            boards: starting_generation,
            children: Children::Ungenerated,
            player_turn: PlayerTurn::PlayerOne,
        };

        let layer_two = generate_layer(&mut layer_one, NonZeroUsize::new(3).unwrap());

        assert!(layer_one.children.is_generated());
        assert_eq!(layer_two.boards.len(), 4);

        let underlying = Board::from_arrays([
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 2],
            [0, 0, 0, 0, 0, 0, 1],
        ]);

        let mut starting = BoardArray::new(0, 1);
        *starting.get_mut(0) = underlying;
        let mut layer_one = Layer {
            boards: starting,
            children: Children::Ungenerated,
            player_turn: PlayerTurn::PlayerOne,
        };

        let mut layer_two = generate_layer(&mut layer_one, NonZeroUsize::new(10).unwrap());

        assert!(layer_one.children.is_generated());
        assert_eq!(layer_two.boards.len(), 7);

        let layer_three = generate_layer(&mut layer_two, NonZeroUsize::new(3).unwrap());

        assert!(layer_two.children.is_generated());
        assert_eq!(layer_three.boards.len(), 49);
    }

    #[test]
    fn win_logged() {
        // Yes winner

        let underlying = Board::from_arrays([
            [2, 2, 2, 1, 0, 2, 2],
            [1, 1, 1, 2, 1, 1, 1],
            [2, 2, 1, 1, 1, 2, 1],
            [1, 1, 2, 2, 1, 1, 2],
            [2, 2, 1, 1, 2, 2, 1],
            [2, 2, 1, 1, 2, 1, 2],
        ]);

        let mut boards = BoardArray::new(0, 1);
        *boards.get_mut(0) = underlying;

        let mut layer = Layer {
            boards,
            children: Children::Ungenerated,
            player_turn: PlayerTurn::PlayerTwo,
        };

        let layer_two = generate_layer(&mut layer, NonZeroUsize::new(4).unwrap());

        assert_eq!(layer_two.boards.len(), 1);
        assert!(Board::new(layer_two.boards.get(0)).has_winner());

        // No winner

        let mut boards = BoardArray::new(0, 1);
        *boards.get_mut(0) = underlying;

        let mut layer = Layer {
            boards,
            children: Children::Ungenerated,
            player_turn: PlayerTurn::PlayerOne,
        };

        let layer_two = generate_layer(&mut layer, NonZeroUsize::new(4).unwrap());

        assert_eq!(layer_two.boards.len(), 1);
        assert!(!Board::new(layer_two.boards.get(0)).has_winner());
    }

    #[test]
    fn wins_symmetrical() {
        let underlying = Board::from_arrays([
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 1, 1, 1, 0, 0],
        ]);
        let mut boards = BoardArray::new(0, 1);
        *boards.get_mut(0) = underlying;

        let mut layer = Layer {
            boards,
            children: Children::Ungenerated,
            player_turn: PlayerTurn::PlayerTwo,
        };

        let layer_two = generate_layer(&mut layer, NonZeroUsize::new(6).unwrap());

        assert_eq!(layer_two.boards.len(), 4);

        match &layer.children {
            Children::Generated(partitioned_array) => {
                assert!(Board::new(
                    layer_two
                        .boards
                        .get(partitioned_array.get(0)[1].unwrap().get() as usize - 1)
                )
                .has_winner());
            }
            Children::Ungenerated => panic!(),
        }
    }
}

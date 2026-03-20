use std::hash::{DefaultHasher, Hasher};

use dashmap::DashMap;

use crate::consts::BOARD_WIDTH;

fn hash_board(board: &[u8; BOARD_WIDTH]) -> u64 {
    let mut h = DefaultHasher::new();

    let half = BOARD_WIDTH / 2;

    // Making the hash "symmetrical" or in other words making a board hash
    // the same even after being flipped horizontally
    let left_side = board.iter().take(half);
    let right_side = board.iter().rev().take(half);

    // We hash the board from the larger side to the smaller side
    if left_side.ge(right_side) {
        for &byte in board.iter() {
            h.write_u8(byte);
        }
    } else {
        for &byte in board.iter().rev() {
            h.write_u8(byte);
        }
    }

    h.finish()
}

#[derive(Debug, Clone)]
pub struct TranspositionTable<T> {
    underlying: DashMap<u64, T>,
}

impl<T: Clone> TranspositionTable<T> {
    pub fn new() -> Self {
        Self {
            underlying: DashMap::new(),
        }
    }

    pub fn get_or_insert_with(
        &self,
        board: &[u8; BOARD_WIDTH],
        generate_fn: impl FnOnce() -> T,
    ) -> T {
        let hash = hash_board(board);

        // First try to get any pre-existing value using a read lock
        if let Some(existing) = self.underlying.get(&hash) {
            return existing.value().clone();
        }

        // If that fails, use a write lock to either get or set the value
        self.underlying
            .entry(hash)
            .or_insert_with(generate_fn)
            .clone()
    }
}

// #[cfg(test)]
// mod tests {
//     use crate::game_engine::{
//         board::Board,
//         transposition::{IsFlipped, TranspositionTable},
//     };

//     #[test]
//     fn transposes() {
//         let board = Board::from_arrays([
//             [0, 0, 0, 0, 0, 0, 2],
//             [0, 0, 0, 0, 0, 0, 2],
//             [0, 0, 0, 1, 0, 0, 1],
//             [0, 2, 0, 1, 0, 2, 1],
//             [0, 1, 2, 1, 0, 1, 2],
//             [0, 1, 2, 1, 2, 1, 2],
//         ]);

//         let flipped_board = Board::from_arrays([
//             [2, 0, 0, 0, 0, 0, 0],
//             [2, 0, 0, 0, 0, 0, 0],
//             [1, 0, 0, 1, 0, 0, 0],
//             [1, 2, 0, 1, 0, 2, 0],
//             [2, 1, 0, 1, 2, 1, 0],
//             [2, 1, 2, 1, 2, 1, 0],
//         ]);

//         let mut table = TranspositionTable::default();

//         let (state, state_is_flipped) = table.get_board_state(board, false);
//         let (flipped, flipped_is_flipped) = table.get_board_state(flipped_board, false);

//         assert_eq!(state, flipped);
//         assert_eq!(state_is_flipped, IsFlipped::Normal);
//         assert_eq!(flipped_is_flipped, IsFlipped::Flipped);

//         let board = Board::from_arrays([
//             [0, 0, 0, 0, 0, 0, 2],
//             [0, 0, 0, 0, 0, 0, 2],
//             [0, 0, 0, 1, 0, 0, 1],
//             [0, 2, 0, 1, 0, 2, 1],
//             [0, 1, 2, 1, 0, 1, 2],
//             [0, 1, 2, 1, 2, 1, 2],
//         ]);

//         let (clone, clone_is_flipped) = table.get_board_state(board, false);
//         assert_eq!(state, clone);
//         assert_eq!(clone_is_flipped, IsFlipped::Normal);
//     }

//     #[test]
//     fn new_reference() {
//         let board = Board::from_arrays([
//             [0, 0, 0, 0, 0, 0, 2],
//             [0, 0, 0, 0, 0, 0, 2],
//             [0, 0, 0, 1, 0, 0, 1],
//             [0, 2, 0, 1, 0, 2, 1],
//             [0, 1, 2, 1, 0, 1, 2],
//             [0, 1, 2, 1, 2, 1, 2],
//         ]);

//         let mut table = TranspositionTable::default();

//         let (state, _) = table.get_board_state(board, false);
//         drop(state);

//         let flipped_board = Board::from_arrays([
//             [2, 0, 0, 0, 0, 0, 0],
//             [2, 0, 0, 0, 0, 0, 0],
//             [1, 0, 0, 1, 0, 0, 0],
//             [1, 2, 0, 1, 0, 2, 0],
//             [2, 1, 0, 1, 2, 1, 0],
//             [2, 1, 2, 1, 2, 1, 0],
//         ]);

//         let (_, is_flipped) = table.get_board_state(flipped_board, false);
//         assert_eq!(is_flipped, IsFlipped::Normal);
//     }

//     #[test]
//     fn clean_table() {
//         let board = Board::from_arrays([
//             [0, 0, 0, 0, 0, 0, 2],
//             [0, 0, 0, 0, 0, 0, 2],
//             [0, 0, 0, 1, 0, 0, 1],
//             [0, 2, 0, 1, 0, 2, 1],
//             [0, 1, 2, 1, 0, 1, 2],
//             [0, 1, 2, 1, 2, 1, 2],
//         ]);

//         let mut table = TranspositionTable::default();

//         let (state, _) = table.get_board_state(board, false);
//         drop(state);

//         table.clean();

//         assert_eq!(table.table.len(), 0);
//     }
// }

use std::cmp::min;

use itertools::Itertools;

use crate::{
    consts::{BOARD_HEIGHT, BOARD_WIDTH, NUMBER_TO_WIN},
    game_engine::tree::PlayerTurn,
};

#[derive(Debug)]
pub struct Board<'data> {
    underlying: &'data [u8; BOARD_WIDTH],
}

impl<'data> Board<'data> {
    pub fn new(data: &'data [u8; BOARD_WIDTH]) -> Self {
        #[cfg(debug_assertions)]
        {
            for (position, &value) in data.iter().with_position() {
                assert_ne!(value, 0);

                // Only the first and last element should be able to have the top bit set
                use itertools::Position::*;
                match position {
                    Middle | Only => assert_eq!(value & 0b0111_1111, value),
                    _ => (),
                }
            }
        }
        Self { underlying: data }
    }

    pub fn height(&self, column: usize) -> usize {
        // The top bit is reserved for win tracking info
        match self.underlying[column] & 0b0111_1111 {
            0b1000_0000..=0b1111_1111 => unreachable!(),
            0b0100_0000..=0b0111_1111 => 6,
            0b0010_0000..=0b0011_1111 => 5,
            0b0001_0000..=0b0001_1111 => 4,
            0b0000_1000..=0b0000_1111 => 3,
            0b0000_0100..=0b0000_0111 => 2,
            0b0000_0010..=0b0000_0011 => 1,
            0b0000_0001 => 0,
            0 => panic!("Board.underlying has a null column"),
        }
    }

    pub fn full(&self) -> bool {
        (0..BOARD_WIDTH)
            .map(|i| self.height(i))
            .all(|h| h == BOARD_HEIGHT)
    }

    pub fn has_winner(&self) -> bool {
        self.underlying[0] >> 7 == 1
    }

    pub fn drop_piece(&self, piece: PlayerTurn, column: usize) -> Option<[u8; BOARD_WIDTH]> {
        if self.has_winner() {
            panic!("Dropping a piece down a won board");
        }

        let mut child = self.underlying.clone();

        let height = self.height(column);
        if height > 5 {
            return None;
        }

        // First creating the basic column of piece without win tracking data
        let mut pieces = self.underlying[column] & Board::mask_from_height(height);
        pieces += piece.as_bit() << height;

        let new_height = height + 1;
        pieces |= Board::height_indicator_bit(new_height);

        child[column] = pieces;

        // Next finding and recording win tracking data
        if Board::new(&child).does_piece_win(column, height, piece) {
            // The first and last column for symmetry for the transposition hash
            child[0] |= 0b1000_0000;
            child[BOARD_WIDTH - 1] |= 0b1000_0000;
        }

        Some(child)
    }

    pub fn get_piece(&self, column: usize, row: usize) -> Option<PlayerTurn> {
        if self.height(column) < (row + 1) {
            None
        } else {
            Some(PlayerTurn::from_bit((self.underlying[column] >> row) & 0b1))
        }
    }

    fn mask_from_height(height: usize) -> u8 {
        match height {
            6 => 0b11_1111,
            5 => 0b01_1111,
            4 => 0b00_1111,
            3 => 0b00_0111,
            2 => 0b00_0011,
            1 => 0b00_0001,
            0 => 0b00_0000,
            _ => panic!("mask_from_height passed a height > 6"),
        }
    }

    fn height_indicator_bit(height: usize) -> u8 {
        match height {
            6 => 0b100_0000,
            5 => 0b010_0000,
            4 => 0b001_0000,
            3 => 0b000_1000,
            2 => 0b000_0100,
            1 => 0b000_0010,
            0 => 0b000_0001,
            _ => panic!("height_indicator_bit passed a height > 6"),
        }
    }

    fn does_piece_win(&self, column: usize, row: usize, piece: PlayerTurn) -> bool {
        const FIRST_WINNING_ROW: usize = NUMBER_TO_WIN - 1;
        if row >= FIRST_WINNING_ROW {
            // Vertical wins are easiest to check
            let matching_pieces = match piece {
                PlayerTurn::PlayerOne => 0b0000,
                PlayerTurn::PlayerTwo => 0b1111,
            };

            if (self.underlying[column] >> (row - FIRST_WINNING_ROW)) & 0b1111 == matching_pieces {
                return true;
            }
        }

        let explore =
            |bound, horizontal_movement: isize, vertical_movement: isize, increment: &mut usize| {
                for i in 1..=bound {
                    let column_offset = i * horizontal_movement;
                    let c = ((column as isize) + column_offset) as usize;

                    let row_offset = i * vertical_movement;
                    let r = ((row as isize) + row_offset) as usize;

                    if self.get_piece(c, r) == Some(piece) {
                        *increment += 1;
                    } else {
                        break;
                    }
                }
            };

        let rightward_depth = (BOARD_WIDTH - column - 1) as isize;
        let leftward_depth = column as isize;

        // Next easiest is horizontal
        let mut horizontal = 1;
        explore(rightward_depth, 1, 0, &mut horizontal);
        explore(leftward_depth, -1, 0, &mut horizontal);

        if horizontal >= NUMBER_TO_WIN {
            return true;
        }

        let upward_depth = min(NUMBER_TO_WIN - 1, BOARD_HEIGHT - row - 1) as isize;
        let downward_depth = min(NUMBER_TO_WIN - 1, row) as isize;

        // Diagonal down and to the right
        let mut down_right_diagonal = 1;
        explore(
            min(rightward_depth, downward_depth),
            1,
            -1,
            &mut down_right_diagonal,
        );
        explore(
            min(leftward_depth, upward_depth),
            -1,
            1,
            &mut down_right_diagonal,
        );

        if down_right_diagonal >= NUMBER_TO_WIN {
            return true;
        }

        // Diagonal down and to the left
        let mut down_left_diagonal = 1;
        explore(
            min(leftward_depth, downward_depth),
            -1,
            -1,
            &mut down_left_diagonal,
        );
        explore(
            min(rightward_depth, upward_depth),
            1,
            1,
            &mut down_left_diagonal,
        );

        if down_left_diagonal >= NUMBER_TO_WIN {
            return true;
        }

        false
    }

    pub fn from_arrays(arrays: [[u8; BOARD_WIDTH]; BOARD_HEIGHT]) -> [u8; BOARD_WIDTH] {
        let mut underlying = [1; BOARD_WIDTH];
        let mut board = Board::new(&underlying);

        for row in arrays.iter().rev() {
            for (column, piece) in row.iter().enumerate() {
                let piece = match *piece {
                    1 => PlayerTurn::PlayerOne,
                    2 => PlayerTurn::PlayerTwo,
                    _ => continue,
                };

                underlying = board.drop_piece(piece, column).unwrap();
                board = Board::new(&underlying);
            }
        }

        underlying
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        consts::{BOARD_HEIGHT, BOARD_WIDTH},
        game_engine::{board::Board, tree::PlayerTurn},
    };

    #[test]
    fn from_arrays() {
        let underlying = Board::from_arrays([
            [0, 0, 0, 0, 0, 0, 2],
            [0, 0, 0, 0, 0, 0, 2],
            [0, 0, 0, 0, 0, 0, 1],
            [0, 2, 0, 0, 0, 2, 1],
            [0, 1, 2, 0, 0, 1, 2],
            [0, 1, 2, 0, 2, 1, 2],
        ]);
        let board = Board::new(&underlying);

        let ones = [(1, 0), (1, 1), (5, 0), (5, 1), (6, 2), (6, 3)];
        let twos = [
            (1, 2),
            (2, 0),
            (2, 1),
            (4, 0),
            (5, 2),
            (6, 0),
            (6, 1),
            (6, 4),
            (6, 5),
        ];

        for col in 0..BOARD_WIDTH {
            for row in 0..BOARD_HEIGHT {
                match board.get_piece(col, row) {
                    Some(piece) => {
                        if piece == PlayerTurn::PlayerTwo {
                            assert!(twos.contains(&(col, row)));
                        } else {
                            assert!(ones.contains(&(col, row)));
                        }
                    }
                    None => {
                        assert!(!ones.contains(&(col, row)));
                        assert!(!twos.contains(&(col, row)));
                    }
                }
            }
        }
    }

    #[test]
    fn get_piece() {
        let underlying = Board::from_arrays([
            [0, 0, 0, 0, 0, 0, 2],
            [0, 0, 0, 0, 0, 0, 2],
            [0, 0, 0, 0, 0, 0, 1],
            [0, 2, 0, 0, 0, 2, 1],
            [0, 1, 2, 0, 0, 1, 2],
            [0, 1, 2, 0, 2, 1, 2],
        ]);
        let board = Board::new(&underlying);

        assert_eq!(underlying[0], 0b1);
        assert_eq!(board.get_piece(0, 5), None);
        assert_eq!(board.get_piece(0, 3), None);
        assert_eq!(board.get_piece(0, 2), None);
        assert_eq!(board.get_piece(0, 1), None);
        assert_eq!(board.get_piece(0, 0), None);

        assert_eq!(underlying[1], 0b1100);
        assert_eq!(board.get_piece(1, 5), None);
        assert_eq!(board.get_piece(1, 3), None);
        assert_eq!(board.get_piece(1, 2), Some(PlayerTurn::PlayerTwo));
        assert_eq!(board.get_piece(1, 1), Some(PlayerTurn::PlayerOne));
        assert_eq!(board.get_piece(1, 0), Some(PlayerTurn::PlayerOne));

        assert_eq!(underlying[6], 0b1110011);
        assert_eq!(board.get_piece(6, 5), Some(PlayerTurn::PlayerTwo));
        assert_eq!(board.get_piece(6, 3), Some(PlayerTurn::PlayerOne));
        assert_eq!(board.get_piece(6, 2), Some(PlayerTurn::PlayerOne));
        assert_eq!(board.get_piece(6, 1), Some(PlayerTurn::PlayerTwo));
        assert_eq!(board.get_piece(6, 0), Some(PlayerTurn::PlayerTwo));
    }

    #[test]
    fn win_test() {
        // Vertical

        let underlying = Board::from_arrays([
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 1, 0, 0, 0],
            [0, 0, 0, 1, 0, 0, 0],
            [0, 0, 0, 1, 0, 0, 0],
        ]);
        let board = Board::new(&underlying);

        let next = board.drop_piece(PlayerTurn::PlayerOne, 3).unwrap();
        let next_board = Board::new(&next);

        assert!(next_board.has_winner());

        // Horizontal

        let underlying = Board::from_arrays([
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0],
            [0, 1, 1, 1, 0, 0, 0],
        ]);
        let board = Board::new(&underlying);

        let next = board.drop_piece(PlayerTurn::PlayerOne, 0).unwrap();
        let next_board = Board::new(&next);

        assert!(next_board.has_winner());

        let underlying = Board::from_arrays([
            [1, 1, 0, 1, 0, 0, 0],
            [2, 2, 2, 1, 0, 0, 0],
            [2, 2, 1, 2, 0, 0, 0],
            [1, 1, 2, 1, 0, 0, 0],
            [2, 2, 1, 1, 0, 0, 0],
            [1, 1, 2, 2, 0, 0, 0],
        ]);
        let board = Board::new(&underlying);

        let next = board.drop_piece(PlayerTurn::PlayerOne, 2).unwrap();
        let next_board = Board::new(&next);

        assert!(next_board.has_winner());

        // Diag down right

        let underlying = Board::from_arrays([
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 1, 0, 0, 0],
            [0, 0, 0, 2, 0, 0, 0],
            [0, 0, 0, 2, 2, 1, 0],
            [0, 0, 0, 2, 2, 2, 1],
        ]);
        let board = Board::new(&underlying);

        let next = board.drop_piece(PlayerTurn::PlayerOne, 4).unwrap();
        let next_board = Board::new(&next);

        assert!(next_board.has_winner());

        // Diag down left

        let underlying = Board::from_arrays([
            [0, 0, 0, 0, 0, 0, 1],
            [0, 0, 0, 0, 0, 1, 2],
            [0, 0, 0, 0, 1, 1, 2],
            [0, 0, 0, 0, 1, 2, 2],
            [0, 0, 2, 1, 2, 2, 1],
            [0, 2, 2, 1, 2, 2, 2],
        ]);
        let board = Board::new(&underlying);

        let next = board.drop_piece(PlayerTurn::PlayerOne, 3).unwrap();
        let next_board = Board::new(&next);

        assert!(next_board.has_winner());
    }

    #[test]
    fn no_win_test() {
        // Vertical

        let underlying = Board::from_arrays([
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 2, 0, 0, 0],
            [0, 0, 0, 1, 0, 0, 0],
            [0, 0, 0, 1, 0, 0, 0],
            [0, 0, 0, 1, 0, 0, 0],
            [0, 0, 0, 2, 0, 0, 0],
        ]);
        let board = Board::new(&underlying);

        let next = board.drop_piece(PlayerTurn::PlayerOne, 3).unwrap();
        let next_board = Board::new(&next);

        assert!(!next_board.has_winner());

        // Horizontal

        let underlying = Board::from_arrays([
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0],
            [0, 1, 1, 0, 2, 1, 1],
        ]);
        let board = Board::new(&underlying);

        let next = board.drop_piece(PlayerTurn::PlayerOne, 3).unwrap();
        let next_board = Board::new(&next);

        assert!(!next_board.has_winner());
    }
}

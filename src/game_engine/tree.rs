use std::num::NonZeroU32;

use crate::{
    consts::BOARD_WIDTH,
    game_engine::partition::{BoardArray, ChildIndexArray},
};

pub type BoardIndex = NonZeroU32;
pub type IndexPrimitive = u32;

pub struct DecisionTree {
    pub current_board_state: [u8; BOARD_WIDTH],
    pub layers: Vec<Layer>,
}

#[derive(Debug)]
pub struct Layer {
    pub boards: BoardArray, // storing a column in a u8 works by "Capping" the end of the column with a 1 followed by zeroes
    pub children: Children,
    pub player_turn: PlayerTurn,
}

#[derive(Debug)]
pub enum Children {
    Generated(ChildIndexArray),
    Ungenerated,
}

impl Children {
    pub fn is_generated(&self) -> bool {
        match self {
            Children::Generated(_) => true,
            Children::Ungenerated => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerTurn {
    PlayerOne,
    PlayerTwo,
}

impl PlayerTurn {
    pub fn next(&self) -> Self {
        match self {
            Self::PlayerOne => Self::PlayerTwo,
            Self::PlayerTwo => Self::PlayerOne,
        }
    }

    pub fn as_bit(&self) -> u8 {
        match self {
            Self::PlayerOne => 0,
            Self::PlayerTwo => 1,
        }
    }

    pub fn from_bit(bit: u8) -> Self {
        match bit {
            0 => Self::PlayerOne,
            1 => Self::PlayerTwo,
            _ => panic!("Passed a non bit value to PlayerTurn::from_bit"),
        }
    }
}

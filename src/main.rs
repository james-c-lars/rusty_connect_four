use std::{num::NonZeroUsize, thread::available_parallelism, time::Instant};

use rusty_connect_four::game_engine::{layer_generator::generate_layer, partition::{BoardArray, ParitionedContainer}, tree::{Children, Layer, PlayerTurn}};

fn main() {
    let mut layers = Vec::new();

    layers.push(Layer {
        boards: BoardArray::new(1, 1),
        children: Children::Ungenerated,
        player_turn: PlayerTurn::PlayerTwo,
    });

    let cores = available_parallelism().unwrap();//NonZeroUsize::new(1).unwrap();//////

    let start = Instant::now();

    while layers.len() < 13 {
        let next_layer = generate_layer(layers.last_mut().unwrap(), cores);
        layers.push(next_layer);
    }

    let end = Instant::now();

    println!("Generation of 13 layers took {:?} seconds", (end - start).as_secs_f32());
    println!("Number of cores used: {:?}", cores);
    let len = layers.last().unwrap().boards.len();
    println!("Size of last layer: {:?}", len);
    println!("Last board generated: {:?}", layers.last().unwrap().boards.get(len - 1));
}

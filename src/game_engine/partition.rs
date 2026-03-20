use crate::{consts::BOARD_WIDTH, game_engine::tree::BoardIndex};

pub type BoardArray = PartitionedArray<BOARD_WIDTH, u8>;
pub type BoardVec = PartitionedVec<BOARD_WIDTH, u8>;
pub type ChildIndexArray = PartitionedArray<BOARD_WIDTH, Option<BoardIndex>>;

pub trait ParitionedContainer<const PARTITION_SIZE: usize, T> {
    fn as_slice(&self) -> PartitionedSlice<'_, PARTITION_SIZE, T>;

    fn as_slice_mut(&mut self) -> PartitionedSliceMut<'_, PARTITION_SIZE, T>;

    fn len(&self) -> usize {
        self.as_slice().len()
    }

    fn get(&self, index: usize) -> &[T; PARTITION_SIZE] {
        self.as_slice().consuming_get(index)
    }

    fn get_mut(&mut self, index: usize) -> &mut [T; PARTITION_SIZE] {
        self.as_slice_mut().consuming_get_mut(index)
    }

    fn iter(&self) -> PartitionIter<'_, PARTITION_SIZE, T> {
        self.as_slice().into_iter()
    }

    fn iter_mut(&mut self) -> PartitionIterMut<'_, PARTITION_SIZE, T> {
        self.as_slice_mut().into_iter()
    }
}

#[derive(Debug)]
pub struct PartitionedVec<const PARTITION_SIZE: usize, T> {
    underlying: Vec<T>,
}

impl<const PARTITION_SIZE: usize, T: Clone> PartitionedVec<PARTITION_SIZE, T> {
    pub fn new() -> Self {
        Self {
            underlying: Vec::new(),
        }
    }

    pub fn new_from(base_value: T, len: usize) -> Self {
        Self {
            underlying: vec![base_value; len * PARTITION_SIZE],
        }
    }

    pub fn into_inner(self) -> Vec<T> {
        self.underlying
    }

    pub fn push(&mut self, item: [T; PARTITION_SIZE]) {
        self.underlying.extend_from_slice(&item);
    }

    pub fn trim_to_len(mut self, len: usize) -> PartitionedArray<PARTITION_SIZE, T> {
        self.underlying.truncate(len * PARTITION_SIZE);
        self.underlying.shrink_to_fit();

        PartitionedArray {
            underlying: self.underlying.into_boxed_slice(),
        }
    }
}

impl<const PARTITION_SIZE: usize, T> ParitionedContainer<PARTITION_SIZE, T>
    for PartitionedVec<PARTITION_SIZE, T>
{
    fn as_slice(&self) -> PartitionedSlice<'_, PARTITION_SIZE, T> {
        PartitionedSlice {
            underlying: &self.underlying,
        }
    }

    fn as_slice_mut(&mut self) -> PartitionedSliceMut<'_, PARTITION_SIZE, T> {
        PartitionedSliceMut {
            underlying: &mut self.underlying,
        }
    }
}

#[derive(Debug)]
pub struct PartitionedArray<const PARTITION_SIZE: usize, T> {
    underlying: Box<[T]>,
}

impl<const PARTITION_SIZE: usize, T: Clone> PartitionedArray<PARTITION_SIZE, T> {
    pub fn new(base_value: T, len: usize) -> Self {
        Self {
            underlying: vec![base_value; len * PARTITION_SIZE].into_boxed_slice(),
        }
    }

    pub fn into_inner(self) -> Box<[T]> {
        self.underlying
    }
}

impl<const PARTITION_SIZE: usize, T> ParitionedContainer<PARTITION_SIZE, T>
    for PartitionedArray<PARTITION_SIZE, T>
{
    fn as_slice(&self) -> PartitionedSlice<'_, PARTITION_SIZE, T> {
        PartitionedSlice {
            underlying: &self.underlying,
        }
    }

    fn as_slice_mut(&mut self) -> PartitionedSliceMut<'_, PARTITION_SIZE, T> {
        PartitionedSliceMut {
            underlying: &mut self.underlying,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PartitionedSlice<'data, const PARTITION_SIZE: usize, T> {
    underlying: &'data [T],
}

impl<'slice, 'data: 'slice, const PARTITION_SIZE: usize, T>
    PartitionedSlice<'data, PARTITION_SIZE, T>
{
    pub fn len(&self) -> usize {
        self.underlying.len() / PARTITION_SIZE
    }

    pub fn get(&'slice self, index: usize) -> &'slice [T; PARTITION_SIZE] {
        PartitionedSlice {
            underlying: &self.underlying,
        }
        .consuming_get(index)
    }

    fn consuming_get(self, index: usize) -> &'data [T; PARTITION_SIZE] {
        let start = index * PARTITION_SIZE;
        self.underlying[start..].first_chunk().unwrap()
    }

    pub fn split_at(self, mid: usize) -> (Self, Self) {
        let (one, two) = self.underlying.split_at(mid * PARTITION_SIZE);

        (Self { underlying: one }, Self { underlying: two })
    }

    pub fn into_inner(self) -> &'data [T] {
        self.underlying
    }

    pub fn iter(&'slice self) -> PartitionIter<'slice, PARTITION_SIZE, T> {
        PartitionIter {
            remaining: Some(PartitionedSlice {
                underlying: &self.underlying,
            }),
        }
    }
}

impl<'data, const PARTITION_SIZE: usize, T> IntoIterator
    for PartitionedSlice<'data, PARTITION_SIZE, T>
{
    type Item = <PartitionIter<'data, PARTITION_SIZE, T> as Iterator>::Item;

    type IntoIter = PartitionIter<'data, PARTITION_SIZE, T>;

    fn into_iter(self) -> Self::IntoIter {
        Self::IntoIter {
            remaining: Some(self),
        }
    }
}

#[derive(Debug)]
pub struct PartitionedSliceMut<'data, const PARTITION_SIZE: usize, T> {
    underlying: &'data mut [T],
}

impl<'slice, 'data: 'slice, const PARTITION_SIZE: usize, T>
    PartitionedSliceMut<'data, PARTITION_SIZE, T>
{
    pub fn get_mut(&'slice mut self, index: usize) -> &'slice mut [T; PARTITION_SIZE] {
        PartitionedSliceMut {
            underlying: self.underlying,
        }
        .consuming_get_mut(index)
    }

    fn consuming_get_mut(self, index: usize) -> &'data mut [T; PARTITION_SIZE] {
        let start = index * PARTITION_SIZE;
        self.underlying[start..].first_chunk_mut().unwrap()
    }

    pub fn split_at_mut(self, mid: usize) -> (Self, Self) {
        let (one, two) = self.underlying.split_at_mut(mid * PARTITION_SIZE);

        (Self { underlying: one }, Self { underlying: two })
    }

    pub fn into_inner(self) -> &'data mut [T] {
        self.underlying
    }

    pub fn downgrade(&'slice self) -> PartitionedSlice<'slice, PARTITION_SIZE, T> {
        PartitionedSlice {
            underlying: self.underlying,
        }
    }

    pub fn iter_mut(&'slice mut self) -> PartitionIterMut<'slice, PARTITION_SIZE, T> {
        PartitionIterMut {
            remaining: Some(PartitionedSliceMut {
                underlying: &mut self.underlying,
            }),
        }
    }
}

impl<'slice, 'data: 'slice, const PARTITION_SIZE: usize, T> ParitionedContainer<PARTITION_SIZE, T>
    for PartitionedSliceMut<'data, PARTITION_SIZE, T>
{
    fn as_slice(&self) -> PartitionedSlice<'_, PARTITION_SIZE, T> {
        self.downgrade()
    }

    fn as_slice_mut(&mut self) -> PartitionedSliceMut<'_, PARTITION_SIZE, T> {
        PartitionedSliceMut {
            underlying: &mut self.underlying,
        }
    }
}

impl<'data, const PARTITION_SIZE: usize, T> IntoIterator
    for PartitionedSliceMut<'data, PARTITION_SIZE, T>
{
    type Item = <PartitionIterMut<'data, PARTITION_SIZE, T> as Iterator>::Item;

    type IntoIter = PartitionIterMut<'data, PARTITION_SIZE, T>;

    fn into_iter(self) -> Self::IntoIter {
        Self::IntoIter {
            remaining: Some(self),
        }
    }
}

#[derive(Debug)]
pub struct PartitionIter<'data, const PARTITION_SIZE: usize, T> {
    remaining: Option<PartitionedSlice<'data, PARTITION_SIZE, T>>,
}

impl<'data, const PARTITION_SIZE: usize, T> Iterator for PartitionIter<'data, PARTITION_SIZE, T> {
    type Item = &'data [T; PARTITION_SIZE];

    fn next(&mut self) -> Option<Self::Item> {
        let len = self.remaining.as_ref().map(|slice| slice.len()).unwrap();
        if len < 1 {
            return None;
        }

        let (next, remaining) = self.remaining.take().unwrap().split_at(1);
        self.remaining = Some(remaining);

        Some(next.into_inner().first_chunk().unwrap())
    }
}

#[derive(Debug)]
pub struct PartitionIterMut<'data, const PARTITION_SIZE: usize, T> {
    remaining: Option<PartitionedSliceMut<'data, PARTITION_SIZE, T>>,
}

impl<'data, const PARTITION_SIZE: usize, T> Iterator
    for PartitionIterMut<'data, PARTITION_SIZE, T>
{
    type Item = &'data mut [T; PARTITION_SIZE];

    fn next(&mut self) -> Option<Self::Item> {
        let len = self.remaining.as_ref().map(|slice| slice.len()).unwrap();
        if len < 1 {
            return None;
        }

        let (next, remaining) = self.remaining.take().unwrap().split_at_mut(1);
        self.remaining = Some(remaining);

        Some(next.into_inner().first_chunk_mut().unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::{ParitionedContainer, PartitionedArray};

    #[test]
    fn iteration() {
        let mut array = PartitionedArray::<2, _>::new(0, 4);

        for i in 0..array.len() {
            *array.get_mut(i) = [i * 2, i * 2 + 1];
        }

        assert_eq!(
            array.into_inner(),
            vec![0, 1, 2, 3, 4, 5, 6, 7].into_boxed_slice()
        );

        let mut array = PartitionedArray::<2, _>::new(0, 4);

        for (i, value) in array.iter_mut().enumerate() {
            *value = [i * 2, i * 2 + 1];
        }

        assert_eq!(
            array.into_inner(),
            vec![0, 1, 2, 3, 4, 5, 6, 7].into_boxed_slice()
        );
    }
}

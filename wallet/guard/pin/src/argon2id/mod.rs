// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Argon2id (RFC 9106, version 1.3) with one lane, without a key and without further data.
//!
//! No library of the short list for this program has it, so it stands here in the one form that
//! the service needs. The tests compare it with the reference implementation.

mod blake2b;

use blake2b::blake2b;
use zeroize::Zeroizing;

/// Length of the salt in bytes.
pub(crate) const SALT: usize = 16;
/// Length of the result in bytes.
const TAG: usize = 32;
/// 64-bit words of one block of 1 KiB.
const WORDS: usize = 128;
/// Parts of a pass. In the first two of the first pass the places do not depend on the secret.
const SLICES: usize = 4;

type Block = [u64; WORDS];

/// What one hash costs.
#[derive(Clone, Copy)]
pub(crate) struct Cost {
    /// Memory in KiB, a multiple of 4 and at least 8.
    pub(crate) memory: u32,
    /// Passes over the memory.
    pub(crate) passes: u32,
}

/// The slow hash of a secret.
pub(crate) fn argon2id(secret: &[u8], salt: &[u8; SALT], cost: Cost) -> Zeroizing<[u8; TAG]> {
    let start = first_hash(secret, salt, cost);
    let length = usize::try_from(cost.memory).unwrap_or(usize::MAX);
    let mut memory = Zeroizing::new(vec![[0_u64; WORDS]; length]);
    for (number, block) in (0_u32..).zip(memory.iter_mut().take(2)) {
        let mut seed = Zeroizing::new(Vec::with_capacity(start.len().saturating_add(8)));
        seed.extend_from_slice(start.as_slice());
        seed.extend_from_slice(&number.to_le_bytes());
        seed.extend_from_slice(&0_u32.to_le_bytes());
        *block = read(&long_hash::<{ WORDS * 8 }>(&seed));
    }
    for pass in 0..cost.passes {
        for slice in 0..SLICES {
            fill(&mut memory, cost, pass, slice);
        }
    }
    let mut last = Zeroizing::new([0_u8; WORDS * 8]);
    let words = memory.last().copied().map(Zeroizing::new);
    let bytes = words
        .iter()
        .flat_map(|block| block.iter())
        .flat_map(|word| word.to_le_bytes());
    for (to, from) in last.iter_mut().zip(bytes) {
        *to = from;
    }
    long_hash::<TAG>(last.as_slice())
}

/// `H0`: every parameter and every input with its length.
fn first_hash(secret: &[u8], salt: &[u8; SALT], cost: Cost) -> Zeroizing<[u8; 64]> {
    let size = |bytes: &[u8]| u32::try_from(bytes.len()).unwrap_or(u32::MAX).to_le_bytes();
    let numbers = [1, 32, cost.memory, cost.passes, 0x13, 2].map(u32::to_le_bytes);
    let mut input = Zeroizing::new(Vec::with_capacity(128));
    input.extend(numbers.iter().flatten());
    for part in [secret, salt.as_slice(), &[], &[]] {
        input.extend_from_slice(&size(part));
        input.extend_from_slice(part);
    }
    blake2b(64, &input)
}

/// `H'`: a hash of any length above zero.
fn long_hash<const N: usize>(input: &[u8]) -> Zeroizing<[u8; N]> {
    let mut hash = Zeroizing::new([0_u8; N]);
    let length = u32::try_from(N).unwrap_or(u32::MAX).to_le_bytes();
    let mut first = Zeroizing::new(Vec::with_capacity(input.len().saturating_add(4)));
    first.extend_from_slice(&length);
    first.extend_from_slice(input);
    if N <= 64 {
        let part = blake2b(u8::try_from(N).unwrap_or(64), &first);
        copy(&mut *hash, &*part);
        return hash;
    }
    // Every part but the last gives its first 32 bytes; the last has the length that is left.
    let mut part = blake2b(64, &first);
    let mut rest = hash.as_mut_slice();
    while rest.len() > 64 {
        let (now, later) = rest.split_at_mut(32);
        copy(now, &*part);
        part = blake2b(u8::try_from(later.len().min(64)).unwrap_or(64), &*part);
        rest = later;
    }
    copy(rest, &*part);
    hash
}

fn copy(to: &mut [u8], from: &[u8]) {
    for (to, from) in to.iter_mut().zip(from) {
        *to = *from;
    }
}

fn read(bytes: &[u8; WORDS * 8]) -> Block {
    let mut block = [0; WORDS];
    for (word, bytes) in block.iter_mut().zip(bytes.as_chunks::<8>().0) {
        *word = u64::from_le_bytes(*bytes);
    }
    block
}

/// Fills one quarter of the memory.
#[expect(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "every place is below the length of the memory, which is a multiple of four"
)]
fn fill(memory: &mut [Block], cost: Cost, pass: u32, slice: usize) {
    let length = memory.len();
    let segment = length / SLICES;
    let blind = pass == 0 && slice < 2;
    let mut places = Places::new(cost, pass, slice);
    let start = if pass == 0 && slice == 0 { 2 } else { 0 };
    for index in start..segment {
        let present = slice * segment + index;
        let before = (present + length - 1) % length;
        let choice = if blind {
            places.at(index)
        } else {
            memory[before][0]
        };
        let (area, first) = if pass == 0 {
            (present - 1, 0)
        } else {
            (length - segment + index - 1, (slice + 1) % SLICES * segment)
        };
        let reference = (first + back(choice, area)) % length;
        let next = mix(&memory[before], &memory[reference]);
        for (to, from) in memory[present].iter_mut().zip(next) {
            *to ^= from;
        }
    }
}

/// A place in the area that prefers the blocks written last.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the products of two numbers below 2^32 fit, and the area is above zero"
)]
fn back(choice: u64, area: usize) -> usize {
    let low = choice & 0xffff_ffff;
    let size = u64::try_from(area).unwrap_or(0);
    let far = (size * (low * low >> 32)) >> 32;
    area - 1 - usize::try_from(far).unwrap_or(0)
}

/// The places that do not depend on the secret.
struct Places {
    input: Block,
    output: Block,
}

impl Places {
    fn new(cost: Cost, pass: u32, slice: usize) -> Self {
        let mut input = [0; WORDS];
        let slice = u64::try_from(slice).unwrap_or(0);
        let head = [
            u64::from(pass),
            0,
            slice,
            u64::from(cost.memory),
            u64::from(cost.passes),
            2,
        ];
        for (to, from) in input.iter_mut().zip(head) {
            *to = from;
        }
        let mut places = Self {
            input,
            output: [0; WORDS],
        };
        places.next();
        places
    }

    fn next(&mut self) {
        self.input[6] = self.input[6].wrapping_add(1);
        let zero = [0; WORDS];
        self.output = mix(&zero, &mix(&zero, &self.input));
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "the rest of a division by the length"
    )]
    fn at(&mut self, index: usize) -> u64 {
        let place = index % WORDS;
        if place == 0 && index > 0 {
            self.next();
        }
        self.output[place]
    }
}

/// `G`: two blocks become one.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "rows and columns below eight give places below 128"
)]
fn mix(one: &Block, other: &Block) -> Block {
    let mut sum = *one;
    for (to, from) in sum.iter_mut().zip(other) {
        *to ^= from;
    }
    let mut block = sum;
    for row in 0..8 {
        permute(&mut block, std::array::from_fn(|place| row * 16 + place));
    }
    for column in 0..8 {
        let place = |place: usize| column * 2 + place / 2 * 16 + place % 2;
        permute(&mut block, std::array::from_fn(place));
    }
    for (to, from) in block.iter_mut().zip(sum) {
        *to ^= from;
    }
    block
}

/// `P`: the round of BLAKE2b with a multiplication, on sixteen words of the block.
#[expect(clippy::indexing_slicing, reason = "the caller names places below 128")]
fn permute(block: &mut Block, places: [usize; 16]) {
    let mut v = places.map(|place| block[place]);
    turn(&mut v, [0, 4, 8, 12]);
    turn(&mut v, [1, 5, 9, 13]);
    turn(&mut v, [2, 6, 10, 14]);
    turn(&mut v, [3, 7, 11, 15]);
    turn(&mut v, [0, 5, 10, 15]);
    turn(&mut v, [1, 6, 11, 12]);
    turn(&mut v, [2, 7, 8, 13]);
    turn(&mut v, [3, 4, 9, 14]);
    for (place, word) in places.into_iter().zip(v) {
        block[place] = word;
    }
}

#[inline]
#[expect(clippy::indexing_slicing, reason = "the caller names places below 16")]
fn turn(v: &mut [u64; 16], [a, b, c, d]: [usize; 4]) {
    v[a] = add(v[a], v[b]);
    v[d] = (v[d] ^ v[a]).rotate_right(32);
    v[c] = add(v[c], v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(24);
    v[a] = add(v[a], v[b]);
    v[d] = (v[d] ^ v[a]).rotate_right(16);
    v[c] = add(v[c], v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(63);
}

#[inline]
fn add(one: u64, other: u64) -> u64 {
    let product = (one & 0xffff_ffff).wrapping_mul(other & 0xffff_ffff);
    one.wrapping_add(other)
        .wrapping_add(product.wrapping_mul(2))
}

#[cfg(test)]
mod tests {
    use super::{Cost, SALT, argon2id};

    fn hash(secret: &[u8], salt: [u8; SALT], memory: u32, passes: u32) -> String {
        let hash = argon2id(secret, &salt, Cost { memory, passes });
        hash.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// The results of the reference implementation in C, for one lane and 32 bytes.
    // Verifies: IDN-004.
    #[test]
    fn it_gives_the_hashes_of_the_reference_implementation() {
        let rising = |first: u8| std::array::from_fn(|place| first + u8::try_from(place).unwrap());
        for (secret, salt, memory, passes, expected) in [
            (
                "738291",
                rising(0),
                8,
                1,
                "c0092dac1a265da529403ed4d3e59cbb79e2aae9cb8e3853f5cce1109be982f3",
            ),
            (
                "738291",
                rising(0),
                19_456,
                2,
                "1a2c0bc043dbcb2915079da5713c1e95e6f850d870015fe54c78b8ef014a039d",
            ),
            (
                "0000",
                [0xff; SALT],
                19_456,
                2,
                "7c25ef97ca09e7d42db0aec4478e7fbdb32d54c29a7ff748e71d63cf09d9a1a9",
            ),
            (
                "12345678",
                rising(16),
                19_456,
                2,
                "4d117373f610bc2629544054ee2552acbf31e8fb64747664fa5db6d0752266f4",
            ),
        ] {
            assert_eq!(hash(secret.as_bytes(), salt, memory, passes), expected);
        }
    }
}

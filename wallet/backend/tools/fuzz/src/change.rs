// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Makes new inputs out of good ones.

use testdata::Rng;

/// Longest input that is made.
const LONGEST: usize = 1 << 16;

/// Pieces that readers stumble over: ends of ranges, marks of formats, odd characters.
const PIECES: [&[u8]; 34] = [
    b"0",
    b"-1",
    b"9223372036854775807",
    b"9223372036854775808",
    b"-9223372036854775808",
    b"18446744073709551616",
    b"1e999",
    b"0.00000000000000000001",
    b"NaN",
    b"null",
    b"{}",
    b"[[[[[[[[[[[[[[[[",
    b"\"",
    b"\\u0000",
    b"\\ud800",
    b"{{",
    b"}}",
    b"<![CDATA[",
    b"<!DOCTYPE a [<!ENTITY b \"c\">]>",
    b"&#0;",
    b"</",
    b";;;;",
    b",,,,",
    b"\r\n",
    b"\n:61:",
    b"\0",
    b"\xff",
    b"\xef\xbb\xbf",
    b"\xe2\x80\xae",
    b"\xd9\xa1\xd9\xa2",
    b"\xf0\x9f\x92\xb8",
    b"\xff\xff\xff\xff",
    b"\x00\x00\x00\x00",
    b"\x80\x00\x00\x00",
];

/// The inputs of one target, the same for the same seed.
#[derive(Debug)]
pub struct Changer {
    chance: Rng,
    pool: Vec<Vec<u8>>,
}

fn at(chance: &mut Rng, bound: usize) -> usize {
    let bound = u64::try_from(bound).unwrap_or(0);
    usize::try_from(chance.below(bound)).unwrap_or(0)
}

impl Changer {
    /// Starts from these good inputs.
    #[must_use]
    pub fn new(seed: u64, pool: Vec<Vec<u8>>) -> Self {
        let chance = Rng::new(seed);
        Self { chance, pool }
    }

    /// Keeps an input that did something new.
    pub fn keep(&mut self, input: &[u8]) {
        self.pool.push(input.to_vec());
    }

    fn one_of_the_pool(&mut self) -> Vec<u8> {
        let place = at(&mut self.chance, self.pool.len());
        self.pool.get(place).cloned().unwrap_or_default()
    }

    /// The next input: one to eight changes of an earlier one.
    pub fn next_input(&mut self) -> Vec<u8> {
        let mut input = self.one_of_the_pool();
        for _ in 0..=at(&mut self.chance, 8) {
            self.change(&mut input);
        }
        input.truncate(LONGEST);
        input
    }

    fn piece(&mut self, input: &[u8]) -> Vec<u8> {
        let from = at(&mut self.chance, input.len());
        let length = at(&mut self.chance, 64);
        input.iter().skip(from).take(length).copied().collect()
    }

    fn change(&mut self, input: &mut Vec<u8>) {
        let place = at(&mut self.chance, input.len().saturating_add(1));
        let byte = u8::try_from(self.chance.below(256)).unwrap_or(0);
        match self.chance.below(9) {
            // One bit.
            0 => {
                if let Some(old) = input.get_mut(place) {
                    *old ^= 1 << (byte % 8);
                }
            }
            // One byte.
            1 => {
                if let Some(old) = input.get_mut(place) {
                    *old = byte;
                }
            }
            2 => input.insert(place, byte),
            // The end is missing.
            3 => input.truncate(place),
            // A part is missing.
            4 => {
                let until = place.saturating_add(at(&mut self.chance, 32));
                input.drain(place..until.min(input.len()));
            }
            // A piece that is known to be hard.
            5 | 6 => {
                let which = at(&mut self.chance, PIECES.len());
                let piece = PIECES.get(which).copied().unwrap_or_default();
                input.splice(place..place, piece.iter().copied());
            }
            // A part again, up to 256 times.
            7 => {
                let times = at(&mut self.chance, 256);
                let piece = self.piece(input).repeat(times);
                input.splice(place..place, piece);
            }
            // The rest of another input.
            _ => {
                let other = self.one_of_the_pool();
                let from = at(&mut self.chance, other.len());
                input.truncate(place);
                input.extend(other.iter().skip(from));
            }
        }
    }
}

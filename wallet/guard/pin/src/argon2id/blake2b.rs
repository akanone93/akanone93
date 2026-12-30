// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `BLAKE2b` (RFC 7693) without a key, as far as Argon2id needs it.

use zeroize::Zeroizing;

const BLOCK: usize = 128;

const START: [u64; 8] = [
    0x6a09_e667_f3bc_c908,
    0xbb67_ae85_84ca_a73b,
    0x3c6e_f372_fe94_f82b,
    0xa54f_f53a_5f1d_36f1,
    0x510e_527f_ade6_82d1,
    0x9b05_688c_2b3e_6c1f,
    0x1f83_d9ab_fb41_bd6b,
    0x5be0_cd19_137e_2179,
];

/// The order of the words in each of the ten different rounds.
const ORDER: [[usize; 16]; 10] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
    [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
    [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
    [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
    [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
];

/// The hash of `input` with a length of 1 to 64 bytes; the rest of the 64 bytes is zero.
pub(super) fn blake2b(length: u8, input: &[u8]) -> Zeroizing<[u8; 64]> {
    let mut state = START;
    if let Some(first) = state.first_mut() {
        *first ^= 0x0101_0000 ^ u64::from(length);
    }
    let mut counter = 0_u128;
    let mut blocks = input.chunks(BLOCK).peekable();
    // An empty input has one block of zeros.
    let mut next = Some(blocks.next().unwrap_or_default());
    while let Some(bytes) = next {
        let mut block = Zeroizing::new([0_u8; BLOCK]);
        for (to, from) in block.iter_mut().zip(bytes) {
            *to = *from;
        }
        counter = counter.wrapping_add(u128::try_from(bytes.len()).unwrap_or(0));
        next = blocks.next();
        compress(&mut state, &block, counter, next.is_none());
    }
    let mut hash = Zeroizing::new([0_u8; 64]);
    let bytes = state.iter().flat_map(|word| word.to_le_bytes());
    for (to, from) in hash.iter_mut().zip(bytes).take(usize::from(length)) {
        *to = from;
    }
    hash
}

fn compress(state: &mut [u64; 8], block: &[u8; BLOCK], counter: u128, last: bool) {
    let mut words = Zeroizing::new([0_u64; 16]);
    for (word, bytes) in words.iter_mut().zip(block.as_chunks::<8>().0) {
        *word = u64::from_le_bytes(*bytes);
    }
    let (low, high) = halves(counter);
    let [h0, h1, h2, h3, h4, h5, h6, h7] = *state;
    let [i0, i1, i2, i3, i4, i5, i6, i7] = START;
    let end = if last { u64::MAX } else { 0 };
    let mut v = [
        h0,
        h1,
        h2,
        h3,
        h4,
        h5,
        h6,
        h7,
        i0,
        i1,
        i2,
        i3,
        i4 ^ low,
        i5 ^ high,
        i6 ^ end,
        i7,
    ];
    for order in ORDER.iter().chain(ORDER.iter().take(2)) {
        round(&mut v, &ordered(&words, order));
    }
    let (left, right) = v.split_at(8);
    for ((word, one), other) in state.iter_mut().zip(left).zip(right) {
        *word ^= one ^ other;
    }
}

fn halves(counter: u128) -> (u64, u64) {
    let bytes = counter.to_le_bytes();
    let (chunks, _) = bytes.as_chunks::<8>();
    let mut words = chunks.iter().map(|half| u64::from_le_bytes(*half));
    (words.next().unwrap_or(0), words.next().unwrap_or(0))
}

#[expect(
    clippy::indexing_slicing,
    reason = "every number of the fixed table is below 16"
)]
fn ordered(words: &[u64; 16], order: &[usize; 16]) -> Zeroizing<[u64; 16]> {
    Zeroizing::new(order.map(|place| words[place]))
}

fn round(v: &mut [u64; 16], m: &[u64; 16]) {
    mix(v, [0, 4, 8, 12], m[0], m[1]);
    mix(v, [1, 5, 9, 13], m[2], m[3]);
    mix(v, [2, 6, 10, 14], m[4], m[5]);
    mix(v, [3, 7, 11, 15], m[6], m[7]);
    mix(v, [0, 5, 10, 15], m[8], m[9]);
    mix(v, [1, 6, 11, 12], m[10], m[11]);
    mix(v, [2, 7, 8, 13], m[12], m[13]);
    mix(v, [3, 4, 9, 14], m[14], m[15]);
}

#[expect(
    clippy::indexing_slicing,
    reason = "the callers above name places below 16 only"
)]
#[expect(
    clippy::many_single_char_names,
    reason = "the letters are those of RFC 7693"
)]
fn mix(v: &mut [u64; 16], [a, b, c, d]: [usize; 4], one: u64, other: u64) {
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(one);
    v[d] = (v[d] ^ v[a]).rotate_right(32);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(24);
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(other);
    v[d] = (v[d] ^ v[a]).rotate_right(16);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(63);
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a failed step stops the test")]

    use super::blake2b;

    fn hex(bytes: &[u8]) -> String {
        use std::fmt::Write as _;
        bytes.iter().fold(String::new(), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
    }

    /// The first is the example of RFC 7693, appendix A.
    // Verifies: IDN-004.
    #[test]
    fn it_gives_the_published_hashes() {
        let expected = "ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d1\
             7d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923";
        assert_eq!(hex(&*blake2b(64, b"abc")), expected);
        let expected = "786a02f742015903c6c6fd852552d272912f4740e15847618a86e217f71f5419\
             d25e1031afee585313896444934eb04b903a685b1448b755d56f701afe9be2ce";
        assert_eq!(hex(&*blake2b(64, b"")), expected);
    }

    // Verifies: IDN-004.
    #[test]
    fn a_full_block_is_the_last_one() {
        let one = blake2b(32, &[7; 128]);
        let other = blake2b(32, &[7; 129]);
        assert_ne!(*one, *other);
        assert!(one.iter().skip(32).all(|byte| *byte == 0));
    }
}

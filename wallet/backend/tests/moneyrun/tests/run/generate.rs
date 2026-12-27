// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Steps from a seed. A step chooses earlier quotes and movements by a number that is taken
//! modulo what there is, so that a shortened sequence stays a sequence.

use moneymodel::{Side, Who};

/// Persons, and how many of them have a second wallet: 50 wallets.
pub(crate) const PERSONS: usize = 40;
pub(crate) const SECOND: usize = 10;

#[derive(Clone, Debug)]
pub(crate) enum Step {
    Quote {
        from: usize,
        to: usize,
        units: i64,
        second: bool,
    },
    Submit {
        quote: u64,
        confirm: bool,
        wrong: bool,
        stop: u32,
    },
    /// The same key again; `other` sends another quote of the same payer with it.
    Again {
        sent: u64,
        other: Option<u64>,
    },
    Decide {
        movement: u64,
        approve: bool,
        who: Who,
    },
    Expire,
    Fund {
        wallet: usize,
        units: i64,
    },
    Clock {
        secs: i64,
    },
    Rules {
        fee: i64,
        daily: i64,
    },
    Block {
        wallet: usize,
        side: Option<Side>,
    },
    Screen {
        clear: bool,
    },
}

pub(crate) struct Dice(u64);

impl Dice {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub(crate) fn roll(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, most: usize) -> usize {
        usize::try_from(self.roll() % most as u64).unwrap()
    }

    fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())]
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
}

/// Few wallets are hot, so that the actors meet; the second wallets of the first persons come
/// right after their number of persons.
fn wallet(dice: &mut Dice) -> usize {
    match dice.below(10) {
        0..=5 => dice.below(4),
        6 => PERSONS + dice.below(4),
        _ => dice.below(PERSONS + SECOND),
    }
}

/// With `one`, every payment leaves the first wallet.
pub(crate) fn steps(seed: u64, count: usize, one: bool) -> Vec<Step> {
    let mut dice = Dice::new(seed);
    (0..count).map(|_| step(&mut dice, one)).collect()
}

fn step(dice: &mut Dice, one: bool) -> Step {
    match dice.below(100) {
        0..=34 => {
            let from = if one { 0 } else { wallet(dice) };
            let units = match dice.below(10) {
                0..=4 => dice.of(&[700, 1_000, 7_000]),
                5 => dice.of(&[40_000, 90_000, 150_000]),
                _ => 1 + dice.below(30_000) as i64,
            };
            Step::Quote {
                from,
                to: wallet(dice),
                units,
                second: dice.one_in(8),
            }
        }
        35..=66 => Step::Submit {
            quote: dice.roll(),
            confirm: !dice.one_in(5),
            wrong: dice.one_in(20),
            stop: if dice.one_in(15) {
                1 + dice.below(12) as u32
            } else {
                0
            },
        },
        67..=72 => Step::Again {
            sent: dice.roll(),
            other: dice.one_in(3).then(|| dice.roll()),
        },
        73..=80 => Step::Decide {
            movement: dice.roll(),
            approve: !dice.one_in(4),
            who: match dice.below(10) {
                0 => Who::Payer,
                1 => Who::Stranger,
                _ => Who::Guardian,
            },
        },
        81..=82 => Step::Expire,
        83..=86 => Step::Fund {
            wallet: wallet(dice),
            units: dice.of(&[500, 20_000, 80_000]),
        },
        87..=92 => Step::Clock {
            secs: dice.of(&[1, 37, 121, 601, 3_601, 90_001]),
        },
        93..=94 => Step::Rules {
            fee: dice.of(&[0, 10, 30, 50, 333, 500]),
            daily: dice.of(&[50_000, 200_000, 10_000_000]),
        },
        95..=97 => Step::Block {
            wallet: wallet(dice),
            side: dice.of(&[
                None,
                None,
                Some(Side::Out),
                Some(Side::In),
                Some(Side::Both),
            ]),
        },
        _ => Step::Screen {
            clear: !dice.one_in(3),
        },
    }
}

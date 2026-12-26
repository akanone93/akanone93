// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The money model (testing.md §5.1): what the documents say a step must answer, in plain code
//! over its own whole numbers. It shares no code with the modules that it judges.

mod model;
mod order;

pub use model::{Model, Mov, Quote, Setup};
pub use order::{Record, Unordered, find_order};

/// The side of a wallet that is blocked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    /// No money leaves.
    Out,
    /// No money comes in.
    In,
    /// Neither.
    Both,
}

impl Side {
    const fn stops_out(self) -> bool {
        matches!(self, Self::Out | Self::Both)
    }

    const fn stops_in(self) -> bool {
        matches!(self, Self::In | Self::Both)
    }
}

/// Who decides for the second person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Who {
    /// The person the rule names: the one after the payer.
    Guardian,
    /// Somebody the rule does not name.
    Stranger,
    /// The payer.
    Payer,
}

/// A step with every choice made. Quotes, movements and keys are numbers of the run.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Op {
    /// Asks for a quote of a payment between two wallets.
    Quote {
        /// Number of the quote.
        id: u32,
        /// Wallet that pays.
        from: usize,
        /// Wallet that gets.
        to: usize,
        /// Amount in minor units.
        units: i64,
        /// Whether a second person must approve.
        second: bool,
    },
    /// Submits a quote; also the same key again.
    Submit {
        /// Number of the quote.
        quote: u32,
        /// Number of the idempotency key.
        key: u32,
        /// Whether a suspected duplicate is confirmed.
        confirm: bool,
        /// Whether the approval is of something else.
        wrong: bool,
    },
    /// The decision of a second person.
    Decide {
        /// Number of the movement: the key that made it.
        movement: u32,
        /// Approve or decline.
        approve: bool,
        /// Who decides.
        who: Who,
    },
    /// The job of the engine.
    Expire,
    /// Money comes in from the institution.
    Fund {
        /// The wallet.
        wallet: usize,
        /// Amount in minor units.
        units: i64,
    },
    /// The clock goes forward.
    Clock {
        /// Seconds.
        secs: i64,
    },
    /// New fees and limits.
    Rules {
        /// Fixed fee of a payment to another person.
        fee: i64,
        /// Most a person sends in a day.
        daily: i64,
    },
    /// Blocks or frees a wallet.
    Block {
        /// The wallet.
        wallet: usize,
        /// What is blocked; nothing frees it.
        side: Option<Side>,
    },
    /// Screening clears or refuses from now on.
    Screen {
        /// Whether payments are cleared.
        clear: bool,
    },
}

/// What the system answered.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Answer {
    /// A quote.
    Quoted {
        /// The fee.
        fee: i64,
        /// The tax.
        tax: i64,
        /// What leaves the source.
        total: i64,
        /// Whether it warns of a duplicate.
        duplicate: bool,
    },
    /// A movement in its present state.
    Moved {
        /// The key that made it.
        movement: u32,
        /// Its state.
        state: &'static str,
        /// Why it was refused.
        reason: Option<String>,
    },
    /// A refusal by its registered code; nothing was stored.
    Refused(String),
    /// Done, with nothing to say.
    Done,
    /// The system did not answer as an engine may.
    Broken(String),
}

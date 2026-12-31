// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `settlement` finds around it in this program. The module answers from its own tables:
//! batches, positions and payout accounts with their end. Everything below still waits for its
//! other side, and nothing here is ever a yes: no batch is closed, nothing is paid and nobody is
//! believed. A payment is unknown and not "never sent", so nothing is paid twice once the
//! payments of `movement` answer.

use kit_db::Tx;
use kit_ids::Instant;
use settlement::{
    Balances, Booking, Crossings, Day, Decision, Destination, Errand, Facts, FilePart, Item, Level,
    Needed, NoAnswer, Outside, Own, Part, PayOrder, Payment, Posting, Registration, Shares, Sides,
    Signing, Standing, Statement, Terms, Wanted,
};
use standing::absent;

/// The surroundings of `settlement`.
#[derive(Debug, Clone, Copy)]
pub struct Clearing;

impl Sides for Clearing {
    absent! { Err(NoAnswer) =>
        statement(&Wanted, u32) -> Result<Option<Part>, NoAnswer>;
        crossings(&str, &str, Option<&str>) -> Result<Crossings, NoAnswer>;
        position(&str, &str) -> Result<Facts, NoAnswer>;
        needs() -> Result<Vec<Needed>, NoAnswer>;
        owed(&str, &str) -> Result<(i64, i64), NoAnswer>;
        own_money(&str) -> Result<Own, NoAnswer>;
        item(&str) -> Result<Option<Item>, NoAnswer>;
        pdf(&str, u32) -> Result<Option<FilePart>, NoAnswer>;
        errand(&str, &Errand) -> Result<(), NoAnswer>;
    }
    absent! { None =>
        day(&str, &str) -> Option<Day>;
        shares() -> Option<Shares>;
        level() -> Option<Level>;
        business_day() -> Option<String>;
    }
    absent! { false =>
        signed_by_hand(&str, &str, (&str, &str)) -> bool;
        watch_receives(&str, &str) -> bool;
        exit_open(&str) -> bool;
        may_sign(&Signing<'_>) -> bool;
    }
    absent! { Payment::Unknown =>
        post(&Posting) -> Payment;
    }
}

impl Outside for Clearing {
    absent! { Err(NoAnswer) =>
        lines(&str, i64, Option<i64>) -> Result<Statement, NoAnswer>;
        balances(&str, &str) -> Result<Balances, NoAnswer>;
        book(&mut Tx<'_>, &Booking<'_>) -> Result<Vec<String>, NoAnswer>;
        register(&Registration<'_>) -> Result<Option<Destination>, NoAnswer>;
        destination(&str) -> Result<Option<Destination>, NoAnswer>;
        end_destination(&str) -> Result<Destination, NoAnswer>;
    }
    absent! { None =>
        wallet_of(&str, &str) -> Option<String>;
        charge(&str, &str, i64) -> Option<i64>;
        business_day_end(&str, u32) -> Option<Instant>;
        next_payout(&str) -> Option<Instant>;
        terms(&str) -> Option<Terms>;
    }
    absent! { false =>
        may_decide(&Decision<'_>) -> bool;
        scheduled(&str, u32) -> bool;
    }
    absent! { Payment::Unknown =>
        pay(&PayOrder) -> Payment;
        payment(&str) -> Payment;
    }
    absent! { Standing::Unknown =>
        standing(&str) -> Standing;
    }
}

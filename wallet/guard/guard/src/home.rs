// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What an instance of the guard was given when it was installed. It never comes with a request.

use std::collections::{BTreeMap, BTreeSet};

use proofs::{
    CellId, Checked, Connector, Env, Expected, Gate, Instant, Keys, Owner, RegisterEntry, Single,
    Statement, StatementName, Tolerance,
};

use crate::table::Mode;
use crate::time::DAY;

/// Another part: its identity and the keys with which it signs statements.
#[derive(Clone)]
pub struct Part {
    /// Its identity, `spiffe://<cell>.<environment>/<part>`.
    pub identity: String,
    /// Its keys, each for one type of statement.
    pub keys: Keys,
}

/// The place of the guard: its cell, the parts it listens to, and the keys it trusts.
#[derive(Clone)]
pub struct Home {
    /// The cell.
    pub cell: CellId,
    /// The environment.
    pub env: Env,
    /// Where the balances of customers lie.
    pub mode: Mode,
    /// The institution of the cell.
    pub institution: Owner,
    /// The identity of the guard.
    pub identity: String,
    /// The public key of the key service of the guard, an uncompressed point of P-256: the seal
    /// of the registers is checked with it.
    pub own_key: Vec<u8>,
    /// The part that signs instructions.
    pub engine: Part,
    /// The watch, which signs covers and stop orders.
    pub watch: Part,
    /// The PIN service.
    pub pin: Part,
    /// The identity of `identity`, which registers and ends keys of persons.
    pub identity_part: String,
    /// The identity of `parties`, which may report a changed phone number.
    pub parties_part: String,
    /// The identity of `staff`, which brings the staff key list.
    pub staff_part: String,
    /// The custodians of the key ceremonies.
    pub custodians: Part,
    /// The connector programs by their registered names.
    pub connectors: BTreeMap<String, Part>,
    /// The gates by the names of the connectors for which they send.
    pub gates: BTreeMap<String, Part>,
    /// Connector and value of its status field that say: this request was refused. Every other
    /// value contradicts a statement that nothing was executed.
    pub refusing_status: BTreeSet<(String, String)>,
    /// How far the clock of another part may be ahead.
    pub tolerance: Tolerance,
    /// Milliseconds after midnight UTC at which the business day begins, below 24 h.
    pub day_begins: u64,
    /// The web origins at which staff sign.
    pub origins: Origins,
}

/// The two places at which staff sign.
#[derive(Clone)]
pub struct Origins {
    /// Address of the operations portal, `https://…`.
    pub portal: String,
    /// Address of the safety console, `https://…`.
    pub console: String,
    /// The name for which the security keys were made (`rpId`).
    pub relying_party: String,
}

/// A statement that was used by a request, to be entered into the register in the transaction that
/// stores the answer. The register then says whether it was there before; until then nothing acts.
#[derive(Clone)]
pub struct UsedStatement {
    /// Who has signed it.
    pub issuer: String,
    /// Its ID.
    pub id: String,
    /// Its hash.
    pub hash: [u8; 32],
    /// How long it must be remembered.
    pub until: Instant,
    /// Whether another request may use the same bytes again, as an answer to a name check.
    pub shared: bool,
}

/// One request at one moment. It collects every statement that was opened for it.
pub(crate) struct Desk<'a> {
    pub(crate) home: &'a Home,
    pub(crate) now: Instant,
    pub(crate) used: Vec<UsedStatement>,
}

impl<'a> Desk<'a> {
    pub(crate) const fn new(home: &'a Home, now: Instant) -> Self {
        Self {
            home,
            now,
            used: Vec::new(),
        }
    }

    pub(crate) fn expected<'e>(&'e self, issuer: &'e str) -> Expected<'e> {
        Expected {
            issuer,
            audience: &self.home.identity,
            cell: &self.home.cell,
            env: self.home.env,
            now: self.now,
            tolerance: self.home.tolerance,
        }
    }

    /// Checks a statement of a part and puts it down as used.
    pub(crate) fn open<T: Single>(
        &mut self,
        text: &str,
        from: &Part,
        shared: bool,
    ) -> Option<Statement<Checked<T>>> {
        let received = Statement::received(text.to_owned());
        let unused = received
            .verify::<T>(&self.expected(&from.identity), &from.keys)
            .ok()?;
        let entry = unused.entry();
        let used = put_down(&entry, shared);
        let checked = unused.use_once(entry.entered()).ok()?;
        // One statement can speak for several confirmations of one request.
        let same = |other: &UsedStatement| {
            other.issuer == used.issuer && other.id == used.id && other.hash == used.hash
        };
        if !self.used.iter().any(same) {
            self.used.push(used);
        }
        Some(checked)
    }

    /// Checks a statement of any registered connector and that it names itself.
    pub(crate) fn open_connector(
        &mut self,
        text: &str,
        shared: bool,
    ) -> Option<Statement<Checked<Connector>>> {
        let home = self.home;
        home.connectors.iter().find_map(|(name, part)| {
            let used = self.used.len();
            let checked = self.open::<Connector>(text, part, shared)?;
            if checked.body().connector.as_str() == name {
                return Some(checked);
            }
            self.used.truncate(used);
            None
        })
    }

    /// Checks a statement of the gate of this connector.
    pub(crate) fn open_gate(&mut self, text: &str, name: &str) -> Option<Statement<Checked<Gate>>> {
        let home = self.home;
        self.open::<Gate>(text, home.gates.get(name)?, true)
    }
}

pub(crate) fn put_down(entry: &RegisterEntry<StatementName>, shared: bool) -> UsedStatement {
    UsedStatement {
        issuer: entry.name().iss.as_str().to_owned(),
        id: entry.name().jti.as_str().to_owned(),
        hash: *entry.hash().as_bytes(),
        until: entry.until(),
        shared,
    }
}

impl Home {
    /// What a signature of staff is checked against at this moment.
    pub(crate) fn when(&self, now: Instant) -> crate::staff::When<'_> {
        crate::staff::When {
            now,
            day_begins: self.day_begins(),
            origins: &self.origins,
        }
    }

    /// The beginning of the business day in milliseconds after midnight, below 24 h.
    pub(crate) fn day_begins(&self) -> u64 {
        self.day_begins.checked_rem(DAY).unwrap_or(0)
    }
}

/// The beginning of the business day that holds the moment.
pub(crate) fn day_of_begins(moment: Instant, begins: u64) -> Instant {
    crate::time::start_of(moment, DAY, begins)
}

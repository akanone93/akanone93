// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Whether a movement of the old cell is applied again (recovery §4.1). Its lines must be those
//! that its type gives, and its proof must be genuine for exactly them. A type without a check in
//! this build is left out and named.

use proofs::{Connector, Expected, Hash, RegisterEntry, Seen, Statement, Tolerance, Word as _};

use crate::Fault;
use crate::evidence::Proof;
use crate::model::{Model, Movement};
use crate::ports::{Keyring, Outside, Posting, Restored, Trust};

/// The types between two wallets of the cell.
const INSIDE: [&str; 2] = ["p2p_transfer", "own_transfer"];
/// The types that leave the institution.
pub(crate) const EXITS: [&str; 3] = ["bank_transfer_out", "account_transfer", "instant_out"];
/// Money from outside.
const INBOUND: &str = "bank_transfer_in";

/// What becomes of a movement.
pub(crate) enum Verdict {
    /// Applied: the journal and what its proof is, which counts once.
    Apply {
        journal: String,
        proof: String,
        /// For a movement that leaves: the receiver that the person confirmed.
        receiver: Option<String>,
    },
    /// Left out, with the reason.
    Left(&'static str),
    /// The statement of the bank or network does not hold it yet.
    Waiting,
}

/// Do the lines equal those that the type gives for these amounts, on accounts of these owners?
fn fits(model: &Model, m: &Movement, lines: &[(Posting, String)]) -> bool {
    let owner = |account: &str| match model.accounts.get(account) {
        Some((owner, currency)) if *currency == m.currency => Some(owner.as_deref()),
        _ => None,
    };
    let inbound = m.kind == INBOUND;
    let inside = INSIDE.contains(&m.kind.as_str());
    let (mut debits, mut arrived, mut sum) = (0_u32, 0_u32, 0_u64);
    for (line, currency) in lines {
        let Some(held) = owner(&line.account) else {
            return false;
        };
        let good = if line.debit {
            debits = debits.saturating_add(1);
            line.amount == m.total
                && line.account == m.source
                && held == (!inbound).then_some(m.party.as_str())
        } else {
            let Some(next) = sum.checked_add(line.amount) else {
                return false;
            };
            sum = next;
            if line.account == m.destination {
                arrived = arrived.saturating_add(1);
                let wanted = (inside || inbound).then_some(m.destination_party.as_str());
                line.amount == m.amount && held == wanted
            } else {
                held.is_none()
            }
        };
        if !good || *currency != m.currency {
            return false;
        }
    }
    debits == 1 && arrived == 1 && sum == m.total && m.source != m.destination
}

/// The first journal of the movement that fits; a further one counts for nothing.
fn journal<'a>(model: &'a Model, id: &str, m: &Movement) -> Option<&'a str> {
    let all = model.journals_of.get(id)?;
    let found = all.iter().find(|journal| {
        model.journals.get(*journal).is_some_and(|j| {
            let lines: Vec<_> = j.lines.values().cloned().collect();
            fits(model, m, &lines)
        })
    });
    found.map(String::as_str)
}

/// The movement as the engine gets it again.
pub(crate) fn restored(model: &Model, id: &str, journal: &str) -> Option<Restored> {
    let m = model.movements.get(id)?;
    let lines = &model.journals.get(journal)?.lines;
    Some(Restored {
        key: format!("movement/{id}"),
        movement: id.to_owned(),
        journal: journal.to_owned(),
        reference: m.reference.clone(),
        state: m.state.clone(),
        kind: m.kind.clone(),
        party: m.party.clone(),
        created_ms: m.created_ms,
        currency: m.currency.clone(),
        lines: lines.values().map(|(line, _)| line.clone()).collect(),
    })
}

/// Whether the number is that of the credited account and of no other.
fn names(model: &Model, m: &Movement, number: &str) -> bool {
    let accounts = model.names.get(Hash::of(number.as_bytes()).as_bytes());
    accounts.is_some_and(|a| a.len() == 1 && a.contains(&m.destination))
}

/// Money from outside: the original message of the connector, and the statement of the bank or
/// network that contains it.
async fn inbound<T: Trust>(
    model: &Model,
    (id, m): (&str, &Movement),
    keys: &Keyring<T>,
    outside: &impl Outside,
) -> Result<Result<String, Verdict>, Fault> {
    let Some(statement) = outside.original(id).await? else {
        return Ok(Err(Verdict::Left("no_original")));
    };
    let (stamp, connectors) = &keys.connectors;
    let expected = Expected {
        issuer: stamp.issuer.as_str(),
        audience: stamp.audience.as_str(),
        cell: &keys.cell,
        env: stamp.env,
        now: proofs::Instant::from_millis(m.created_ms).map_err(|_| Fault::Form)?,
        tolerance: Tolerance::from_millis(5_000).map_err(|_| Fault::Form)?,
    };
    let checked = Statement::received(statement).check::<Connector>(
        &expected,
        connectors,
        RegisterEntry::entered,
    );
    let Ok(checked) = checked else {
        return Ok(Err(Verdict::Left("false")));
    };
    let body = checked.body();
    let Seen::Inbound(seen) = &body.seen else {
        return Ok(Err(Verdict::Left("false")));
    };
    let (amount, currency) = (seen.amount.minor_units(), seen.currency.write());
    if amount != m.amount || currency != m.currency || !names(model, m, seen.to.as_str()) {
        return Ok(Err(Verdict::Left("false")));
    }
    let (connector, external) = (body.connector.as_str(), body.external_ref.as_str());
    let Some(stated) = outside.received(connector, external).await? else {
        return Ok(Err(Verdict::Waiting));
    };
    if (stated.amount, stated.currency, stated.to.as_str()) != (amount, currency, seen.to.as_str())
    {
        return Ok(Err(Verdict::Left("statement_differs")));
    }
    Ok(Ok(format!("inbound/{connector}/{external}")))
}

/// Judges one movement that has a journal.
pub(crate) async fn judge<T: Trust>(
    model: &Model,
    id: &str,
    keys: &Keyring<T>,
    outside: &impl Outside,
) -> Result<Verdict, Fault> {
    let Some(m) = model.movements.get(id) else {
        return Ok(Verdict::Left("no_facts"));
    };
    let kind = m.kind.as_str();
    if !(INSIDE.contains(&kind) || EXITS.contains(&kind) || kind == INBOUND) {
        return Ok(Verdict::Left("no_rule"));
    }
    let Some(journal) = journal(model, id, m) else {
        return Ok(Verdict::Left("false"));
    };
    let mut receiver = None;
    let proof = if kind == INBOUND {
        match inbound(model, (id, m), keys, outside).await? {
            Ok(proof) => proof,
            Err(verdict) => return Ok(verdict),
        }
    } else {
        let Some(sealed) = model.proofs.get(id) else {
            return Ok(Verdict::Left("no_proof"));
        };
        let confirmed = match keys.confirmed(sealed, m)? {
            Proof::Genuine(confirmed) => confirmed,
            Proof::False => return Ok(Verdict::Left("false")),
            Proof::Unreadable => return Ok(Verdict::Left("no_rule")),
        };
        // Inside, the number that the person saw is that of the credited account.
        if INSIDE.contains(&kind) && !names(model, m, &confirmed.to) {
            return Ok(Verdict::Left("false"));
        }
        if EXITS.contains(&kind) {
            receiver = Some(confirmed.to);
        }
        confirmed.reference
    };
    Ok(Verdict::Apply {
        journal: journal.to_owned(),
        proof,
        receiver,
    })
}

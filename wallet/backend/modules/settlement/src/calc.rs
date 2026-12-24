// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The arithmetic of a batch (settlement.md 4.2). Whole minor units, checked; nothing is lost
//! or made: what is not paid and not kept is carried.

use core::fmt::Write as _;

use aws_lc_rs::digest::{SHA256, digest};
use kit_money::{Currency, Money, Ppm};
use serde_json::{Value, json};

use crate::fault::Fault;
use crate::{Line, SettlementLineKind as Kind};

/// The sums of the lines.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Sums {
    pub(crate) gross: i64,
    pub(crate) fees: i64,
    pub(crate) taxes: i64,
    pub(crate) refunds: i64,
    pub(crate) chargebacks: i64,
    pub(crate) corrections: i64,
    /// Net of the payments, the base of the reserve.
    pub(crate) payments: i64,
    /// Everything without `own` lines.
    pub(crate) total: i64,
    /// A line does not have the form of its kind.
    pub(crate) broken: bool,
}

pub(crate) fn add(a: i64, b: i64) -> Result<i64, Fault> {
    a.checked_add(b).ok_or(Fault::Damaged("amount"))
}

pub(crate) fn sub(a: i64, b: i64) -> Result<i64, Fault> {
    a.checked_sub(b).ok_or(Fault::Damaged("amount"))
}

pub(crate) fn sums(lines: &[Line]) -> Result<Sums, Fault> {
    let mut s = Sums::default();
    for line in lines {
        let taken = sub(0, line.net)?;
        match line.kind {
            Kind::Payment => {
                let net = sub(sub(line.gross, line.fee)?, line.tax)?;
                s.broken |= net != line.net || line.gross < 0 || line.fee < 0 || line.tax < 0;
                s.gross = add(s.gross, line.gross)?;
                s.fees = add(s.fees, line.fee)?;
                s.taxes = add(s.taxes, line.tax)?;
                s.payments = add(s.payments, line.net)?;
            }
            Kind::Refund | Kind::Chargeback => {
                s.broken |= line.net > 0 || line.relates_to.is_none();
                let sum = if line.kind == Kind::Refund {
                    &mut s.refunds
                } else {
                    &mut s.chargebacks
                };
                *sum = add(*sum, taken)?;
            }
            Kind::Fee => {
                s.broken |= line.net > 0;
                s.fees = add(s.fees, taken)?;
            }
            Kind::Return => {
                s.broken |= line.net < 0 || line.relates_to.is_none();
                s.corrections = add(s.corrections, line.net)?;
            }
            Kind::Commission | Kind::Correction => s.corrections = add(s.corrections, line.net)?,
            Kind::Own => continue,
        }
        s.total = add(s.total, line.net)?;
    }
    Ok(s)
}

/// SHA-256 over the canonical form (RFC 8785) of the list of lines: the keys of each object in
/// their order, every value a text of codes and digits that needs no escape.
pub(crate) fn hash(lines: &[Line], currency: &str) -> String {
    let rows: Vec<Value> = lines
        .iter()
        .map(|l| {
            json!({"amount": l.net.to_string(), "currency": currency, "kind": l.kind.code(),
                "movement": l.movement_id, "seq": l.seq.to_string()})
        })
        .collect();
    let text = Value::Array(rows).to_string();
    let bytes = digest(&SHA256, text.as_bytes());
    let mut hex = String::new();
    for byte in bytes.as_ref() {
        // Writing into a text does not fail.
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// What goes into the result besides the lines.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Inputs {
    pub(crate) carried_in: i64,
    pub(crate) released: i64,
    /// Reserve that stays after the release.
    pub(crate) reserve_left: i64,
    pub(crate) debt: i64,
    pub(crate) share: Ppm,
    pub(crate) reserve_max: i64,
}

/// The result before the charge of a payout at once.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Figures {
    pub(crate) debt: i64,
    pub(crate) keep: i64,
    pub(crate) available: i64,
}

pub(crate) fn figures(s: &Sums, i: Inputs, currency: Currency) -> Result<Figures, Fault> {
    let available = add(add(s.total, i.carried_in)?, i.released)?;
    let debt = i.debt.clamp(0, available.max(0));
    let after = sub(available, debt)?;
    let room = sub(i.reserve_max, i.reserve_left)?.max(0);
    let base = Money::new(currency, s.payments.max(0));
    let share = base
        .percentage(i.share)
        .map_err(|_| Fault::Damaged("share"))?;
    let keep = share.minor_units().min(room).min(after.max(0));
    Ok(Figures {
        debt,
        keep,
        available: sub(after, keep)?,
    })
}

/// The part of what is available that stays as float, and the part that may be paid
/// (`STL-031`).
pub(crate) fn float(available: i64, ceiling: Option<i64>) -> Result<(i64, i64), Fault> {
    let kept = ceiling.map_or(0, |c| available.clamp(0, c.max(0)));
    Ok((kept, sub(available, kept)?.max(0)))
}

/// Payout, charge and what is carried. A charge never makes a payout negative, and nothing is
/// charged where nothing is paid.
pub(crate) fn result(available: i64, charge: i64, minimum: i64) -> Result<(i64, i64, i64), Fault> {
    let after = sub(available, charge.max(0))?;
    if after <= 0 || after < minimum {
        return Ok((0, 0, available));
    }
    Ok((after, charge.max(0), 0))
}

/// The warnings of `settlement.warnings` that the sums and the history give.
pub(crate) fn warnings(
    s: &Sums,
    payout: i64,
    (paid, average): (i64, i64),
    factor: u32,
    refund_share: Ppm,
) -> Vec<&'static str> {
    let mut found = Vec::new();
    if paid == 0 {
        found.push("first_payout");
    } else if i128::from(payout) > i128::from(average).saturating_mul(i128::from(factor)) {
        found.push("above_average");
    }
    let taken = i128::from(s.refunds).saturating_add(i128::from(s.chargebacks));
    let limit = i128::from(s.gross).saturating_mul(i128::from(refund_share.parts()));
    if taken.saturating_mul(i128::from(Ppm::WHOLE.parts())) > limit {
        found.push("refunds_high");
    }
    found
}

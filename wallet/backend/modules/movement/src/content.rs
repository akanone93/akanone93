// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The function `content` of proofs.md §2.1 for one payment in the app: the bytes that a person
//! confirms, in the canonical form of RFC 8785. The same facts give the same bytes.

use core::fmt::Write as _;

use kit_contract::{EntityRef, PersonalText};
use kit_ids::Instant;
use kit_money::Money;

use crate::engine::Fault;
use crate::payee::{account_type, is_phone};
use crate::quote::code;
use crate::{MovementContent, MovementContentRow};

/// The facts of one payment as the person confirms them.
pub(crate) struct Payment<'a> {
    /// Who pays, if somebody else confirms: the party and the name that is shown (PTY-123).
    pub(crate) whom: Option<(&'a str, &'a str)>,
    pub(crate) act: &'static str,
    pub(crate) quote: &'a str,
    pub(crate) until: &'a str,
    pub(crate) amount: Money,
    pub(crate) to_account: &'a str,
    pub(crate) to_name: &'a str,
    pub(crate) charges: Money,
    pub(crate) total: Money,
    /// With an exchange: what arrives in the other currency, and the rate.
    pub(crate) exchange: Option<(Money, String)>,
    /// Until when what is paid for can be had: cash with a code (CRD-080).
    pub(crate) ends: Option<Instant>,
}

/// One row: key, type and value.
pub(crate) type Row = (&'static str, &'static str, String);

pub(crate) fn value(money: Money) -> String {
    format!("{} {}", money.to_decimal_text(), money.currency().code())
}

/// Whether a text may be shown as a name: 1 to 200 characters without control characters, line
/// breaks or characters that change the direction of writing.
pub(crate) fn is_name(text: &str) -> bool {
    (1..=200).contains(&text.chars().count())
        && !text.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}' | '\u{2029}'
                    | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

/// The rows of the act, in the order in which they are shown.
pub(crate) fn rows(payment: &Payment<'_>) -> Vec<Row> {
    let mut rows = vec![
        ("amount", "amount", value(payment.amount)),
        (
            "to_account",
            // Money for a number without a wallet is sent like any other, to a phone.
            if payment.act == "payment_send" && is_phone(payment.to_account) {
                "phone"
            } else {
                account_type(payment.act)
            },
            payment.to_account.to_owned(),
        ),
        ("to_name", "name", payment.to_name.to_owned()),
        ("name_check", "code", "not_checked".to_owned()),
        ("charges", "amount", value(payment.charges)),
        ("total", "amount", value(payment.total)),
    ];
    if let Some((received, rate)) = &payment.exchange {
        rows.push(("received", "amount", value(*received)));
        rows.push(("rate", "text", rate.clone()));
    }
    if let Some(ends) = payment.ends {
        rows.push(("ends", "instant", ends.to_string()));
    }
    if let Some((_, name)) = payment.whom {
        rows.push(("from", "text", name.to_owned()));
    }
    rows
}

fn text(into: &mut String, value: &str) {
    into.push('"');
    for c in value.chars() {
        match c {
            '"' => into.push_str("\\\""),
            '\\' => into.push_str("\\\\"),
            '\u{8}' => into.push_str("\\b"),
            '\t' => into.push_str("\\t"),
            '\n' => into.push_str("\\n"),
            '\u{c}' => into.push_str("\\f"),
            '\r' => into.push_str("\\r"),
            // Writing into a String does not fail.
            c if u32::from(c) < 0x20 => drop(write!(into, "\\u{:04x}", u32::from(c))),
            c => into.push(c),
        }
    }
    into.push('"');
}

/// The canonical bytes: members and the members of each row sorted by their names.
pub(crate) fn canonical(payment: &Payment<'_>) -> String {
    let whom = Whom {
        party: payment.whom.map(|(party, _)| party),
        hash: None,
    };
    let rows = rows(payment);
    canonical_for(whom, payment.act, payment.quote, &rows, payment.until)
}

/// For whom several persons confirm the same content, and the hash of what it stands for.
#[derive(Clone, Copy, Default)]
pub(crate) struct Whom<'a> {
    /// The company (proofs.md §2.1, member `for`).
    pub(crate) party: Option<&'a str>,
    /// The root of the items of a container.
    pub(crate) hash: Option<&'a str>,
}

/// The canonical bytes of the content of any act.
pub(crate) fn canonical_of(act: &str, reference: &str, rows: &[Row], until: &str) -> String {
    canonical_for(Whom::default(), act, reference, rows, until)
}

/// The same with the members of a content that is confirmed for a company.
pub(crate) fn canonical_for(
    whom: Whom<'_>,
    act: &str,
    reference: &str,
    rows: &[Row],
    until: &str,
) -> String {
    let mut out = String::from("{\"act\":");
    text(&mut out, act);
    for (member, value) in [("for", whom.party), ("hash", whom.hash)] {
        if let Some(value) = value {
            out.push(',');
            text(&mut out, member);
            out.push(':');
            text(&mut out, value);
        }
    }
    out.push_str(",\"ref\":");
    text(&mut out, reference);
    out.push_str(",\"rows\":[");
    for (place, (key, kind, value)) in rows.iter().enumerate() {
        if place > 0 {
            out.push(',');
        }
        out.push_str("{\"key\":");
        text(&mut out, key);
        out.push_str(",\"type\":");
        text(&mut out, kind);
        out.push_str(",\"value\":");
        text(&mut out, value);
        out.push('}');
    }
    out.push_str("],\"until\":");
    text(&mut out, until);
    out.push_str(",\"v\":\"1\"}");
    out
}

/// The content as a message.
pub(crate) fn object(payment: &Payment<'_>, until: Instant) -> Result<MovementContent, Fault> {
    let rows = rows(payment)
        .into_iter()
        .map(|(key, kind, value)| {
            Ok(MovementContentRow {
                key: code(key)?,
                r#type: code(kind)?,
                value: PersonalText::new(value),
            })
        })
        .collect::<Result<_, Fault>>()?;
    let whom = payment.whom.map(|(party, _)| EntityRef::parse(party));
    Ok(MovementContent {
        v: code("1")?,
        act: code(payment.act)?,
        rows,
        r#ref: EntityRef::parse(payment.quote).map_err(|_| Fault::Damaged("ref"))?,
        hash: None,
        until,
        r#for: whom.transpose().map_err(|_| Fault::Damaged("for"))?,
    })
}

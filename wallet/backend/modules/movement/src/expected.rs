// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a quote says beyond the price: the way of the money, when it arrives and the warnings
//! of movement.md §2.1 (MOV-001).

use kit_contract::Code;
use kit_ids::{BusinessDate, Instant};
use kit_money::{Currency, Money};

use crate::engine::{Engine, Fault, outbound};
use crate::exchange::EXCHANGE;
use crate::quote::{Drawn, code};
use crate::{MovementError, QuoteRequest};

const DAY_MS: i64 = 86_400_000;

/// The way and the arrival of a planned payment.
pub(crate) struct Expected {
    /// The connector that would carry it now; none inside the institution.
    pub(crate) route: Option<Code>,
    /// The earliest arrival.
    pub(crate) from: Instant,
    /// The latest arrival.
    pub(crate) to: Instant,
    /// The day of execution, if it is not today.
    pub(crate) day: Option<BusinessDate>,
}

/// When money arrives that takes `seconds` on its way and leaves now, or on a later day.
fn arrival(
    now: Instant,
    day: Option<BusinessDate>,
    seconds: u32,
) -> Result<(Instant, Instant), Fault> {
    let damaged = || Fault::Damaged("arrival");
    let way = i64::from(seconds).checked_mul(1_000).ok_or_else(damaged)?;
    let (from, way) = match day {
        None => (now, Some(way)),
        // It can leave at any time of that day.
        Some(day) => {
            let start = Instant::parse(&format!("{day}T00:00:00.000Z")).map_err(|_| damaged())?;
            (start.max(now), way.checked_add(DAY_MS))
        }
    };
    let to = way
        .and_then(|way| from.unix_millis().checked_add(way))
        .and_then(|ms| Instant::from_unix_millis(ms).ok())
        .ok_or_else(damaged)?;
    Ok((from, to))
}

/// What a quote warns of.
#[derive(Clone, Copy)]
struct Seen<'a> {
    again: bool,
    new_payee: bool,
    later: bool,
    hint: Option<&'a str>,
}

/// The warnings in the order of movement.md §2.1. A hint that is no code is told as unknown and
/// never left out.
fn warnings(seen: Seen<'_>) -> Result<Vec<Code>, Fault> {
    let mut all = Vec::new();
    for (told, name) in [
        (seen.again, "possible_duplicate"),
        (seen.new_payee, "new_payee"),
        (seen.later, "next_business_day"),
    ] {
        if told {
            all.push(code(name)?);
        }
    }
    if let Some(hint) = seen.hint {
        let named = Code::parse(&format!("risk_hint_{hint}"));
        all.push(named.or_else(|_| code("risk_hint_unknown"))?);
    }
    Ok(all)
}

/// Whether the text is a structured reference of movement.md §2.1.
pub(crate) fn is_reference(text: &str) -> bool {
    (1..=35).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || matches!(b, b'/' | b'-'))
}

/// Refuses a reference that would carry free text to the receiver. The debit of a network
/// keeps the reference that the network gave it.
pub(crate) fn referenced(request: &QuoteRequest) -> Result<(), Fault> {
    let own = request.movement_type.as_str() != crate::debit::NETWORK_DEBIT;
    match &request.structured_reference {
        Some(text) if own && !is_reference(text.as_str()) => {
            Err(Fault::invalid("structured_reference"))
        }
        _ => Ok(()),
    }
}

impl Engine {
    /// The later day of execution of what leaves the institution (MOV-006).
    pub(crate) fn day_of(
        &self,
        movement_type: &str,
        currency: Currency,
    ) -> Result<Option<BusinessDate>, Fault> {
        if outbound(movement_type) {
            self.executes_on(movement_type, currency)
        } else {
            Ok(None)
        }
    }

    /// The way that the route rules choose now for what is received, and the arrival. Money
    /// for which no way is open is refused.
    pub(crate) fn expected(
        &self,
        movement_type: &str,
        received: Money,
        day: Option<BusinessDate>,
        now: Instant,
    ) -> Result<Expected, Fault> {
        if !outbound(movement_type) {
            return Ok(Expected {
                route: None,
                from: now,
                to: now,
                day: None,
            });
        }
        let rules = self
            .parts
            .configuration
            .sending(movement_type, received.currency())
            .ok_or(MovementError::NetworkUnavailable)?;
        let (route, _) = rules
            .choose(received.minor_units())
            .ok_or(MovementError::NetworkUnavailable)?;
        let (from, to) = arrival(now, day, route.seconds)?;
        Ok(Expected {
            route: Some(code(&route.connector)?),
            from,
            to,
            day,
        })
    }
}

impl Drawn<'_> {
    pub(crate) fn warnings(&self, again: bool) -> Result<Vec<Code>, Fault> {
        // Money that stays with the same person, or goes back, has no payee.
        let kind = self.request.movement_type.as_str();
        let own = matches!(kind, "own_transfer" | EXCHANGE | crate::shop::REFUND);
        warnings(Seen {
            again,
            new_payee: !own && !self.judged.known_payee,
            later: self.expected.day.is_some(),
            hint: self.judged.hint.as_deref(),
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests may stop")]

    use super::{Seen, arrival, is_reference, warnings};
    use kit_ids::{BusinessDate, Instant};

    // Verifies: MOV-001, MOV-006.
    #[test]
    fn the_arrival_counts_from_the_day_of_execution() {
        let now = Instant::parse("2026-03-10T09:00:00.000Z").unwrap();
        let on = |day: Option<&str>, seconds| {
            let day = day.map(|day| BusinessDate::parse(day).unwrap());
            let (from, to) = arrival(now, day, seconds).unwrap();
            (from.to_string(), to.to_string())
        };
        let text = |from: &str, to: &str| (from.to_owned(), to.to_owned());
        assert_eq!(
            on(None, 10),
            text("2026-03-10T09:00:00.000Z", "2026-03-10T09:00:10.000Z")
        );
        assert_eq!(
            on(Some("2026-03-12"), 10),
            text("2026-03-12T00:00:00.000Z", "2026-03-13T00:00:10.000Z")
        );
        // Never before now, whatever the calendar says.
        assert_eq!(on(Some("2026-03-10"), 0).0, "2026-03-10T09:00:00.000Z");
    }

    // Verifies: MOV-001.
    #[test]
    fn every_warning_is_named_and_a_strange_hint_is_not_lost() {
        let none = Seen {
            again: false,
            new_payee: false,
            later: false,
            hint: None,
        };
        let names = |seen| -> Vec<String> {
            let all = warnings(seen).unwrap();
            all.iter().map(ToString::to_string).collect()
        };
        assert_eq!(names(none), Vec::<String>::new());
        let all = Seen {
            again: true,
            new_payee: true,
            later: true,
            hint: Some("new_device"),
        };
        assert_eq!(
            names(all),
            [
                "possible_duplicate",
                "new_payee",
                "next_business_day",
                "risk_hint_new_device"
            ]
        );
        let strange = Seen {
            hint: Some("a name\n"),
            ..none
        };
        assert_eq!(names(strange), ["risk_hint_unknown"]);
    }

    // Verifies: MOV-093.
    #[test]
    fn a_structured_reference_carries_no_free_text() {
        for good in ["INV-2026/77", "7", &"A".repeat(35)] {
            assert!(is_reference(good), "{good}");
        }
        for bad in ["", "inv-1", "Abebe K", "A_1", "A.1", &"A".repeat(36)] {
            assert!(!is_reference(bad), "{bad}");
        }
    }
}

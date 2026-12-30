// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The answer of another module that is handed on with its code (`ARC-004`).

use core::time::Duration;

use kit_ids::Instant;
use kit_money::{Currency, Money};

use crate::{
    Advice, Class, Failure, Names, Received, ReceivedValue, Retry, UnknownCode, Unresolved, Value,
    codes,
};

/// What another module said instead of an answer.
#[derive(Debug)]
pub enum Handed {
    /// It refused; nothing was carried out.
    Refused(Failure),
    /// It does not know whether it was carried out.
    Unknown(Unresolved),
}

fn value(received: &ReceivedValue) -> Option<Value> {
    Some(match received {
        ReceivedValue::Count(count) => Value::Count(*count),
        ReceivedValue::Amount {
            currency_code,
            minor_units,
        } => Value::Amount(Money::new(
            Currency::parse(currency_code).ok()?,
            *minor_units,
        )),
        ReceivedValue::Text(text) => Value::Instant(Instant::parse(text).ok()?),
        ReceivedValue::Names(names) => Value::Names(Names::of(names.iter().map(String::as_str))?),
    })
}

impl Received {
    /// The answer as this program hands it on: the registered code with its advice and those
    /// values that the register names. The next step stays with the module that knows it.
    /// Nothing for a code or class that this release does not know; then the outcome is
    /// unknown.
    #[must_use]
    pub fn handed_on(&self, class: Class) -> Option<Handed> {
        let code = self.code?;
        let retry = match self.advice {
            Advice::No => Retry::No,
            Advice::After(seconds) => Retry::After(Duration::from_secs(seconds.into())),
            Advice::NewIntention => Retry::NewIntention,
            Advice::ReadState(to_read) => {
                let unknown = UnknownCode::DEADLINE_EXCEEDED;
                return Some(Handed::Unknown(Unresolved::new(unknown, to_read)));
            }
        };
        let values = self.message_args.iter().filter_map(|(name, received)| {
            let place = codes::VALUE_NAMES.binary_search(&name.as_str()).ok()?;
            Some((*codes::VALUE_NAMES.get(place)?, value(received)?))
        });
        let failure = Failure::handed_on(code, class, retry, values.collect());
        Some(Handed::Refused(failure))
    }
}

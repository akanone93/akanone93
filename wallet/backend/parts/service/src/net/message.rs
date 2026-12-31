// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a module tells a person through `messages`: the key of a text and its values. The words,
//! the channels and what a person has switched off are never decided here.

use kit_contract::UuidText;
use kit_ids::{CalendarDate, PartyId};
use kit_money::Money;
use kit_program::ask::NotDone;
use serde_json::{Value, json};

use super::{Net, SEND};

/// The values of the placeholders of one text.
#[derive(Default)]
pub(crate) struct Filled(Vec<Value>);

impl Filled {
    pub(crate) fn text(mut self, name: &str, value: &str) -> Self {
        self.0.push(json!({"name": name, "text": value}));
        self
    }

    pub(crate) fn money(mut self, name: &str, value: Money) -> Self {
        let money = json!({"currencyCode": value.currency().code(),
            "minorUnits": value.minor_units().to_string()});
        self.0.push(json!({"name": name, "money": money}));
        self
    }

    pub(crate) fn date(mut self, name: &str, value: CalendarDate) -> Self {
        let date = value.to_string();
        self.0.push(json!({"name": name, "date": date}));
        self
    }
}

fn body(template: &str, party: PartyId, values: &Filled) -> Value {
    json!({"templateKey": template, "partyId": party.to_string(), "values": values.0})
}

impl Net {
    /// Makes one message. The same key makes it once. A person who cannot be told any more, for
    /// example a party that has ended, counts as told: `messages` has stored why.
    pub(crate) async fn tell(
        &self,
        template: &str,
        party: PartyId,
        key: &UuidText,
        values: Filled,
    ) -> Result<(), NotDone> {
        match self.act(SEND, key, body(template, party, &values)).await {
            Ok(_) => Ok(()),
            Err(fault) if fault.is(2252) => Ok(()),
            Err(fault) => Err(fault),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use kit_contract::Wire as _;
    use kit_money::Currency;

    use super::*;

    // Verifies: ARC-004, MSG-001.
    #[test]
    fn messages_accepts_what_is_sent_and_reads_the_same_values() {
        let party = PartyId::parse("pty_01jv000000e00800000000000a").unwrap();
        let money = Money::new(Currency::parse("XOF").unwrap(), 9_007_199_254_740_993);
        let date = CalendarDate::parse("2027-02-28").unwrap();
        let values = Filled::default()
            .text("reference", "CI-7")
            .money("money", money)
            .date("date", date);
        let sent = body("cash_in_done", party, &values);
        let read = ::messages::SendRequest::accept(sent).unwrap();
        assert_eq!(read.party_id, Some(party));
        assert_eq!(read.template_key.as_str(), "cash_in_done");
        let [reference, amount, day] = &read.values[..] else {
            unreachable!()
        };
        assert!(reference.text.is_some() && reference.money.is_none());
        assert_eq!(amount.money, Some(money));
        assert_eq!(day.date, Some(date));
    }
}

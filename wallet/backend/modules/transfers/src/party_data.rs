// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which data of payer and payee the law asks for (`transfers.partyData`, TRF-085): a list of
//! rules, each written as `way:amount:item+item`. The way is `cross_border`, `domestic`, `any` or
//! a movement type; the amount is `any` or the smallest amount in minor units for which the rule
//! counts.

use kit_contract::Names;
use kit_money::Money;

use crate::TransferError;
use crate::check::Stored;
use crate::fault::Fault;
use crate::module::TransferModule;
use crate::ports::Outside;

/// The items of the sender start with this.
pub(crate) const SENDER: &str = "payer.";
/// What every payment has: the wallet or account that it leaves from.
const OWN_ACCOUNT: &str = "payer.account";

/// One rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartyData {
    way: String,
    from: Option<i64>,
    items: Names,
}

impl PartyData {
    /// Reads one rule. Nothing for any other text: a rule of the law that cannot be read must
    /// not be left out by whoever reads the list.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split(':');
        let (way, amount, items) = (parts.next()?, parts.next()?, parts.next()?);
        let word = |b: u8| b.is_ascii_lowercase() || b == b'_';
        let of_both = |item: &&str| item.starts_with("payer.") || item.starts_with("payee.");
        if parts.next().is_some() || way.is_empty() || !way.bytes().all(word) {
            return None;
        }
        let from = match amount {
            "any" => None,
            digits if digits.bytes().all(|b| b.is_ascii_digit()) => Some(digits.parse().ok()?),
            _ => return None,
        };
        let items = Names::of(items.split('+'))?;
        let known = items.iter().all(|item| of_both(&item));
        (known && !items.is_empty()).then(|| Self {
            way: way.to_owned(),
            from,
            items,
        })
    }

    /// Whether the rule counts. An amount in another currency than that of the pack cannot be
    /// compared here, so the caller gives none and the rule counts.
    fn counts(&self, movement_type: &str, abroad: bool, units: Option<i64>) -> bool {
        let way = match self.way.as_str() {
            "any" => true,
            "cross_border" => abroad,
            "domestic" => !abroad,
            other => other == movement_type,
        };
        let above = |from: i64| units.is_none_or(|units| units >= from);
        way && self.from.is_none_or(above)
    }
}

impl<O: Outside> TransferModule<O> {
    /// The items that the law asks for: of a movement type, or of every amount without one.
    pub(crate) fn asked_by_law(&self, movement_type: &str, amount: Option<Money>) -> Names {
        let (home, rules) = self.outside.party_data();
        let units = amount.filter(|a| a.currency() == home);
        let units = units.map(Money::minor_units);
        let abroad = movement_type == "remit_out";
        let mut items = Names::NONE;
        for rule in &rules {
            if rule.counts(movement_type, abroad, units) {
                for item in rule.items.iter() {
                    items = items.with(item).unwrap_or(items);
                }
            }
        }
        items
    }

    /// Refuses a payment to a bank whose data of payer or payee are not complete.
    pub(crate) async fn complete(
        &self,
        party: &str,
        (movement_type, amount): (&str, Money),
        check: &Stored,
    ) -> Result<(), Fault> {
        let missing = self.lacks(party, movement_type, amount, check.named());
        let missing = missing.await?;
        if missing.is_empty() {
            return Ok(());
        }
        Err(TransferError::SenderReceiverDataMissing { missing }.into())
    }

    /// What a payment to a bank lacks. The account of the payee is known, and its name where
    /// it was checked. Nothing else of a payee is ever asked for, so a further item is missing.
    async fn lacks(
        &self,
        party: &str,
        movement_type: &str,
        amount: Money,
        named: bool,
    ) -> Result<Names, Fault> {
        let asked = self.asked_by_law(movement_type, Some(amount));
        let mut missing = self.sender_missing(party, asked.iter()).await?;
        for item in asked.iter().filter(|item| !item.starts_with(SENDER)) {
            if item != "payee.account" && !(item == "payee.name" && named) {
                missing = missing.with(item).unwrap_or(missing);
            }
        }
        Ok(missing)
    }

    /// Which of the items of the sender are not among the verified data of the party. A name
    /// that the register does not have is given back as `fields`.
    pub(crate) async fn sender_missing<'a>(
        &self,
        party: &str,
        items: impl Iterator<Item = &'a str>,
    ) -> Result<Names, Fault> {
        let asked: Vec<&str> = items
            .filter(|item| item.starts_with(SENDER) && *item != OWN_ACCOUNT)
            .collect();
        let mut missing = Names::NONE;
        if !asked.is_empty() {
            for item in self.outside.sender_lacks(party, &asked).await? {
                let more = missing.with(&item).or_else(|| missing.with("fields"));
                missing = more.unwrap_or(missing);
            }
        }
        Ok(missing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: TRF-085 (U).
    #[test]
    fn a_rule_is_read_whole_or_not_at_all() {
        let rule = PartyData::parse("cross_border:any:payer.name+payee.town").unwrap();
        assert!(rule.counts("remit_out", true, Some(1)));
        assert!(!rule.counts("instant_out", false, Some(1)));
        let above = PartyData::parse("domestic:1000:payee.name").unwrap();
        assert!(above.counts("instant_out", false, Some(1_000)));
        assert!(!above.counts("instant_out", false, Some(999)));
        assert!(above.counts("instant_out", false, None), "another currency");
        let typed = PartyData::parse("bank_transfer_out:any:payee.name").unwrap();
        assert!(typed.counts("bank_transfer_out", false, None));
        assert!(!typed.counts("instant_out", false, None));
        // The rule of a delivered pack.
        let pack = "cross_border:any:payer.name+payer.account+payer.birth_date+payer.town+\
                    payer.country+payee.name+payee.account+payee.town+payee.country";
        assert_eq!(PartyData::parse(pack).unwrap().items.len(), 9);
        for bad in [
            "",
            "none",
            "any:any",
            "any:any:",
            "any:any:payee.name+payee.name",
            "any:any:payee.shoe_size",
            "any:any:amount",
            "any:-1:payee.name",
            "any:1.5:payee.name",
            "any:99999999999999999999:payee.name",
            "Any:any:payee.name",
            ":any:payee.name",
            "any:any:payee.name:more",
        ] {
            assert_eq!(PartyData::parse(bad), None, "{bad}");
        }
    }
}

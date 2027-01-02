// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The answer to `movement.Quote`, written from what passed every check.

use kit_contract::Code;
use kit_ids::Instant;
use pricing_limits::{LineKind, Payer};

use crate::content::Payment;
use crate::definitions::CASH_BY_CODE;
use crate::engine::Fault;
use crate::exchange::act;
use crate::holders::RULE;
use crate::quote::{Drawn, code};
use crate::stored::charges;
use crate::taxes::TAX_MARK;
use crate::{
    MovementApprovalLevel, MovementCharge, MovementContent, MovementPayer, MovementQuote,
    MovementSecondPerson, MovementVersion,
};

/// The end of an order of cash, from the time of its quote: the same when the content is written
/// again. Nothing for every other type.
pub(crate) fn order_ends(
    kind: &str,
    quoted_ms: i64,
    lifetime_ms: Option<i64>,
) -> Result<Option<Instant>, Fault> {
    let Some(lifetime) = lifetime_ms.filter(|_| kind == CASH_BY_CODE) else {
        return Ok(None);
    };
    let ends = quoted_ms.checked_add(lifetime);
    let ends = ends.and_then(|ends| Instant::from_unix_millis(ends).ok());
    ends.ok_or(Fault::Damaged("lifetime")).map(Some)
}

impl Drawn<'_> {
    /// The end of an order of cash, which the person confirms with the amounts (CRD-080).
    fn ends(&self) -> Result<Option<Instant>, Fault> {
        let lifetime = self.service.map(|(_, lifetime, _)| lifetime);
        let kind = self.request.movement_type.as_str();
        order_ends(kind, self.new.now.unix_millis(), lifetime)
    }

    /// The charges of the answer. An exchange shows its margin in money as well (PRL-020); it is
    /// part of the amount and adds nothing to the total.
    fn shown_charges(
        &self,
        (codes, amounts, payers): (&[String], &[i64], &[String]),
    ) -> Result<Vec<MovementCharge>, Fault> {
        let mut shown = charges(codes, amounts, payers, self.request.amount.currency())?;
        if let Some((given, ..)) = &self.exchange {
            shown.push(MovementCharge {
                code: code("margin")?,
                amount: given.margin,
                payer: MovementPayer::Source,
                tax: false,
            });
        }
        Ok(shown)
    }

    pub(crate) fn answer(
        &self,
        content: MovementContent,
        warnings: Vec<Code>,
    ) -> Result<MovementQuote, Fault> {
        let request = self.request;
        let (codes, amounts, payers) = self.lines();
        Ok(MovementQuote {
            quote_id: self.new.id,
            movement_type: request.movement_type.clone(),
            source: request.source.clone(),
            destination: request.destination.clone(),
            amount_mode: request.amount_mode,
            amount: request.amount,
            received: self
                .exchange
                .as_ref()
                .map_or(self.priced.price.receiver_gets, |(given, ..)| {
                    given.received
                }),
            charges: self.shown_charges((&codes, &amounts, &payers))?,
            total: self.priced.price.source_pays,
            rate: self.exchange.as_ref().map(|(_, rate, _)| *rate),
            route: self.expected.route.clone(),
            arrives_from: self.expected.from,
            arrives_to: self.expected.to,
            executes_on: self.expected.day,
            approval_level: self.level().1,
            content: Some(content),
            commission: None,
            second_person: self.second_person()?,
            service_step: self.service.is_some(),
            structured_reference: request.structured_reference.clone(),
            warnings,
            versions: vec![MovementVersion {
                kind: code("definition")?,
                code: request.movement_type.clone(),
                version: self.version,
            }],
            expires_at: self.new.expires,
        })
    }
}

impl Drawn<'_> {
    pub(crate) fn payment<'a>(
        &'a self,
        quote: &'a str,
        until: &'a str,
        whom: Option<(&'a str, &'a str)>,
    ) -> Result<Payment<'a>, Fault> {
        Ok(Payment {
            whom,
            act: act(self.request.movement_type.as_str()),
            quote,
            until,
            amount: self.request.amount,
            to_account: &self.to.account,
            to_name: &self.to.name,
            charges: self.priced.sums.fee.checked_add(self.priced.sums.tax)?,
            total: self.priced.price.source_pays,
            exchange: self
                .exchange
                .as_ref()
                .map(|(given, ..)| (given.received, given.text.clone())),
            ends: self.ends()?,
        })
    }

    /// The columns of the charge lines: code, amount and payer.
    pub(crate) fn lines(&self) -> (Vec<String>, Vec<i64>, Vec<String>) {
        let lines = &self.priced.price.lines;
        (
            lines
                .iter()
                .map(|l| match l.kind {
                    LineKind::Fee => l.code.as_str().to_owned(),
                    _ => format!("{TAX_MARK}{}", l.code.as_str()),
                })
                .collect(),
            lines.iter().map(|l| l.amount.minor_units()).collect(),
            lines.iter().map(|l| payer(l.payer).to_owned()).collect(),
        )
    }

    /// What the request asked, or the other holders of the wallet (MOV-054).
    pub(crate) fn second_person(&self) -> Result<Option<MovementSecondPerson>, Fault> {
        if self.others.is_empty() {
            return Ok(self.request.second_person.clone());
        }
        Ok(Some(MovementSecondPerson {
            rule: code(RULE)?,
            approvers: u32::try_from(self.others.len()).map_err(|_| Fault::Damaged("holders"))?,
            set_by: code("wallets")?,
        }))
    }

    pub(crate) fn level(&self) -> (&'static str, MovementApprovalLevel) {
        level(self.priced.plus)
    }
}

/// The level of a movement that a person confirms: `approve` is the least there is, whatever
/// a rule says (MOV-050).
const fn level(plus: bool) -> (&'static str, MovementApprovalLevel) {
    if plus {
        ("approve_plus", MovementApprovalLevel::ApprovePlus)
    } else {
        ("approve", MovementApprovalLevel::Approve)
    }
}

fn payer(payer: Payer) -> &'static str {
    match payer {
        Payer::Source => "source",
        Payer::Receiver => "receiver",
        Payer::Institution => "institution",
    }
}

#[cfg(test)]
mod tests {
    use super::level;
    use crate::MovementApprovalLevel::{Approve, ApprovePlus};

    // Verifies: MOV-050.
    #[test]
    fn the_least_level_is_an_approval_and_a_rule_can_only_raise_it() {
        assert_eq!(level(false), ("approve", Approve));
        assert_eq!(level(true), ("approve_plus", ApprovePlus));
    }
}

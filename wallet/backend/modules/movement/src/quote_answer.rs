// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The answer to `movement.Quote`, written from what passed every check.

use kit_contract::Code;

use crate::engine::Fault;
use crate::quote::{Drawn, code};
use crate::stored::charges;
use crate::{MovementCharge, MovementContent, MovementPayer, MovementQuote, MovementVersion};

impl Drawn<'_> {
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
            route: None,
            arrives_from: self.new.now,
            arrives_to: self.new.now,
            executes_on: None,
            approval_level: self.level().1,
            content: Some(content),
            commission: None,
            second_person: self.second_person()?,
            service_step: self.service.is_some(),
            structured_reference: None,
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

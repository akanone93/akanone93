// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the settings of an institution may change about a type: raise the approval level
//! (MOV-050) and restrict roles, channels and endpoints (MOV-073). Never its postings,
//! which are part of the definition and have no port.

use kit_db::{RowId, Tx};
use kit_ids::{PartyId, WalletId};
use kit_money::Money;

use crate::engine::{Asker, Engine, Fault, row};
use crate::ports::Rules;
use crate::queries::{FindQuote, KnownPayee};
use crate::stored::Stored;
use crate::{MovementEndpointKind, MovementError, QuoteRequest};

/// What a rule of the settings is asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Case<'a> {
    /// The movement type.
    pub movement_type: &'a str,
    /// The amount.
    pub amount: Money,
    /// `customer`, or the name of the module that executes.
    pub role: &'a str,
    /// The channel.
    pub channel: &'a str,
    /// What kind of endpoint the money goes to.
    pub endpoint: MovementEndpointKind,
    /// Whether this source has completed a payment to this destination before.
    pub known_payee: bool,
    /// What the risk side says about the two parties, if anything.
    pub risk_hint: Option<&'a str>,
}

/// The answer of `movement.approvalRules`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum RuleAnswer {
    /// No rule raises the level of the definition.
    #[default]
    Nothing,
    /// The level that the rule asks for.
    Level(String),
    /// A rule is there and cannot be read.
    Unreadable,
}

impl RuleAnswer {
    /// Whether the stronger approval is asked. A rule never lowers: `session` and `approve`
    /// leave the minimum, and everything not known gives the highest level.
    fn raises(&self) -> bool {
        match self {
            Self::Nothing => false,
            Self::Level(level) => !matches!(level.as_str(), "session" | "approve"),
            Self::Unreadable => true,
        }
    }
}

/// What is moved, by whom and between which two ends.
pub(crate) struct Governed<'a> {
    pub(crate) movement_type: &'a str,
    pub(crate) amount: Money,
    pub(crate) role: &'a str,
    pub(crate) channel: &'a str,
    pub(crate) endpoint: MovementEndpointKind,
    pub(crate) ends: (RowId, RowId),
    pub(crate) parties: (PartyId, PartyId),
}

impl Engine {
    /// Refuses what the institution has restricted, and tells whether the stronger approval
    /// is asked by the threshold or by a rule.
    pub(crate) async fn governed(
        &self,
        tx: &mut Tx<'_>,
        rules: &Rules,
        of: &Governed<'_>,
    ) -> Result<bool, Fault> {
        let (source, destination) = of.ends;
        let known = tx.optional::<KnownPayee>((source, destination)).await?;
        let (from, to) = of.parties;
        let hint = self.parts.screening.risk_hint(tx, from, to).await?;
        let case = Case {
            movement_type: of.movement_type,
            amount: of.amount,
            role: of.role,
            channel: of.channel,
            endpoint: of.endpoint,
            known_payee: matches!(known, Some((true,))),
            risk_hint: hint.as_deref(),
        };
        if self.parts.configuration.restricted(&case) {
            return Err(MovementError::TypeNotAvailable.into());
        }
        // A threshold in another currency cannot be read: the highest level.
        let above = rules.approve_plus_from.is_some_and(|from| {
            of.amount
                .checked_cmp(from)
                .map_or(true, std::cmp::Ordering::is_ge)
        });
        Ok(above || self.parts.configuration.approval_rule(&case).raises())
    }

    /// The same for a quote that is being made.
    pub(crate) async fn governed_quote(
        &self,
        tx: &mut Tx<'_>,
        rules: &Rules,
        (asker, request): (&Asker, &QuoteRequest),
        ((source, destination), parties): ((WalletId, RowId), (PartyId, PartyId)),
    ) -> Result<bool, Fault> {
        let role = match asker.key {
            Some(_) => "customer",
            None => &asker.device,
        };
        let of = Governed {
            movement_type: request.movement_type.as_str(),
            amount: request.amount,
            role,
            channel: asker.channel,
            endpoint: request.destination.kind,
            ends: (row(source.to_bytes()), destination),
            parties,
        };
        self.governed(tx, rules, &of).await
    }

    /// Asks again at the booking: a restriction refuses, and so does a level that has risen
    /// above the one of the quote.
    pub(crate) async fn still_allowed(
        &self,
        tx: &mut Tx<'_>,
        rules: &Rules,
        stored: &Stored,
    ) -> Result<(), Fault> {
        let movement = &stored.movement;
        let initiator = &movement.initiator;
        let role = initiator.module.as_ref().map_or("customer", |m| m.as_str());
        let of = Governed {
            movement_type: movement.movement_type.as_str(),
            amount: movement.amount,
            role,
            channel: initiator.channel.as_str(),
            endpoint: movement.destination.kind,
            ends: (row(stored.source.to_bytes()), stored.destination),
            parties: (stored.party, stored.destination_party),
        };
        if !self.governed(tx, rules, &of).await? {
            return Ok(());
        }
        let quote = movement.quote_id.ok_or(Fault::Damaged("quote"))?;
        let found = tx.optional::<FindQuote>((row(quote.to_bytes()),)).await?;
        if found.is_none_or(|found| found.13 != "approve_plus") {
            return Err(MovementError::ApprovalInvalid.into());
        }
        Ok(())
    }
}

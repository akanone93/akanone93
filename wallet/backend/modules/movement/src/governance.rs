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

/// One rule of `movement.approvalRules`. It applies where everything that it names fits; a
/// rule that names nothing applies always.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalRule {
    /// From this amount on. A sum in another currency cannot be compared and fits.
    pub from: Option<Money>,
    /// Only where the source has, or has not, completed a payment to the destination before.
    pub known_payee: Option<bool>,
    /// Only in this channel.
    pub channel: Option<String>,
    /// Only with this hint of the risk side.
    pub risk_hint: Option<String>,
    /// The level. `session` and `approve` leave the minimum of the definition; every other
    /// word, also one that could not be read, asks for the highest.
    pub level: String,
}

/// The roles, channels and endpoints that an institution has taken from a type. A role is
/// `customer` or the name of the module that executes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Barred {
    /// The roles.
    pub roles: Vec<String>,
    /// The channels.
    pub channels: Vec<String>,
    /// The kinds of endpoint that money goes to.
    pub endpoints: Vec<MovementEndpointKind>,
}

/// What the rules are asked about.
struct Case<'a> {
    amount: Money,
    role: &'a str,
    channel: &'a str,
    endpoint: MovementEndpointKind,
    known_payee: bool,
    risk_hint: Option<&'a str>,
}

/// Whether an amount reaches a threshold. One in another currency cannot be read: it does.
fn reaches(amount: Money, from: Money) -> bool {
    amount
        .checked_cmp(from)
        .map_or(true, std::cmp::Ordering::is_ge)
}

impl Barred {
    fn meets(&self, case: &Case<'_>) -> bool {
        self.roles.iter().any(|role| role == case.role)
            || self.channels.iter().any(|channel| channel == case.channel)
            || self.endpoints.contains(&case.endpoint)
    }
}

impl ApprovalRule {
    /// Whether the stronger approval is asked. A rule never lowers.
    fn raises(&self, case: &Case<'_>) -> bool {
        !matches!(self.level.as_str(), "session" | "approve")
            && self.from.is_none_or(|from| reaches(case.amount, from))
            && self
                .known_payee
                .is_none_or(|known| known == case.known_payee)
            && self
                .channel
                .as_deref()
                .is_none_or(|one| one == case.channel)
            && (self.risk_hint.is_none() || self.risk_hint.as_deref() == case.risk_hint)
    }
}

/// What the rules and the risk side say of a movement.
pub(crate) struct Judged {
    /// The stronger approval is asked, by the threshold or by a rule.
    pub(crate) plus: bool,
    /// The source has completed a payment to the destination before.
    pub(crate) known_payee: bool,
    /// The hint of the risk side.
    pub(crate) hint: Option<String>,
}

/// What is moved, by whom and between which two ends.
pub(crate) struct Governed<'a> {
    pub(crate) amount: Money,
    pub(crate) role: &'a str,
    pub(crate) channel: &'a str,
    pub(crate) endpoint: MovementEndpointKind,
    pub(crate) ends: (RowId, RowId),
    pub(crate) parties: (PartyId, PartyId),
}

impl Engine {
    /// Refuses what the institution has restricted, and tells what is asked and known.
    pub(crate) async fn governed(
        &self,
        tx: &mut Tx<'_>,
        rules: &Rules,
        of: &Governed<'_>,
    ) -> Result<Judged, Fault> {
        let (source, destination) = of.ends;
        let known = tx.optional::<KnownPayee>((source, destination)).await?;
        let (from, to) = of.parties;
        let hint = self.parts.screening.risk_hint(tx, from, to).await?;
        let known_payee = matches!(known, Some((true,)));
        let case = Case {
            amount: of.amount,
            role: of.role,
            channel: of.channel,
            endpoint: of.endpoint,
            known_payee,
            risk_hint: hint.as_deref(),
        };
        if rules.barred.meets(&case) {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let above = rules
            .approve_plus_from
            .is_some_and(|from| reaches(of.amount, from));
        Ok(Judged {
            plus: above || rules.approvals.iter().any(|rule| rule.raises(&case)),
            known_payee,
            hint,
        })
    }

    /// The same for a quote that is being made.
    pub(crate) async fn governed_quote(
        &self,
        tx: &mut Tx<'_>,
        rules: &Rules,
        (asker, request): (&Asker, &QuoteRequest),
        ((source, destination), parties): ((WalletId, RowId), (PartyId, PartyId)),
    ) -> Result<Judged, Fault> {
        let role = match asker.key {
            Some(_) => "customer",
            None => &asker.device,
        };
        let of = Governed {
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
            amount: movement.amount,
            role,
            channel: initiator.channel.as_str(),
            endpoint: movement.destination.kind,
            ends: (row(stored.source.to_bytes()), stored.destination),
            parties: (stored.party, stored.destination_party),
        };
        if !self.governed(tx, rules, &of).await?.plus {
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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests may stop")]

    use super::{ApprovalRule, Barred, Case};
    use crate::MovementEndpointKind::{ExternalAccount, Wallet};
    use kit_money::{Currency, Money};

    fn money(currency: &str, units: i64) -> Money {
        Money::new(Currency::parse(currency).unwrap(), units)
    }

    fn case() -> Case<'static> {
        Case {
            amount: money("ETB", 1_000),
            role: "customer",
            channel: "app",
            endpoint: Wallet,
            known_payee: false,
            risk_hint: Some("new_device"),
        }
    }

    /// A rule of this level that names everything about the case.
    fn rule(level: &str) -> ApprovalRule {
        ApprovalRule {
            from: Some(money("ETB", 1_000)),
            known_payee: Some(false),
            channel: Some("app".to_owned()),
            risk_hint: Some("new_device".to_owned()),
            level: level.to_owned(),
        }
    }

    // Verifies: MOV-050.
    #[test]
    fn a_rule_raises_where_all_of_it_fits_and_never_lowers() {
        assert!(rule("approve+").raises(&case()));
        for unknown in ["", "approve++", "APPROVE", "none"] {
            assert!(rule(unknown).raises(&case()), "{unknown}");
        }
        for lower in ["session", "approve"] {
            assert!(!rule(lower).raises(&case()), "{lower}");
        }
        let changed = |change: &dyn Fn(&mut ApprovalRule)| {
            let mut rule = rule("approve+");
            change(&mut rule);
            rule.raises(&case())
        };
        // Each condition alone keeps it from applying; a missing one never does.
        assert!(!changed(&|r| r.from = Some(money("ETB", 1_001))));
        assert!(!changed(&|r| r.known_payee = Some(true)));
        assert!(!changed(&|r| r.channel = Some("ussd".to_owned())));
        assert!(!changed(&|r| r.risk_hint = Some("other".to_owned())));
        assert!(changed(&|r| {
            (r.from, r.known_payee, r.channel, r.risk_hint) = (None, None, None, None);
        }));
        // What cannot be compared is not let through.
        assert!(changed(&|r| r.from = Some(money("USD", i64::MAX))));
        let quiet = Case {
            risk_hint: None,
            ..case()
        };
        assert!(!rule("approve+").raises(&quiet));
    }

    // Verifies: MOV-073.
    #[test]
    fn each_of_role_channel_and_endpoint_bars_alone() {
        assert!(!Barred::default().meets(&case()));
        let barred = |change: &dyn Fn(&mut Barred)| {
            let mut barred = Barred::default();
            change(&mut barred);
            barred.meets(&case())
        };
        assert!(barred(&|b| b.roles.push("customer".to_owned())));
        assert!(barred(&|b| b.channels.push("app".to_owned())));
        assert!(barred(&|b| b.endpoints.push(Wallet)));
        assert!(!barred(&|b| {
            b.roles.push("transfers".to_owned());
            b.channels.push("ussd".to_owned());
            b.endpoints.push(ExternalAccount);
        }));
    }
}

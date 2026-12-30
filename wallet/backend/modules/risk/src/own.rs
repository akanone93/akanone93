// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Step 1 of `risk.md` §4.2: what the person has set for their own protection.

use kit_db::{At, Tx};
use kit_ids::Instant;

use crate::facts::{Act, Gathered, moves_money};
use crate::fault::Fault;
use crate::judge::{Against, fixed};
use crate::queries::Protections;
use crate::{DecideRequest, RiskDecisionKind, RiskOutcome, RiskStartedBy, Settings};

const BY_INSTITUTION: &[&str] = &[
    "fee",
    "interest",
    "reversal",
    "adjustment",
    "dormancy_transfer",
];

/// Whether an own stop of the person stops this act (§4.2 step 1).
fn stoppable(request: &DecideRequest) -> bool {
    let kind = request.r#type.as_ref().map_or("", |c| c.as_str());
    let institution =
        request.started_by == Some(RiskStartedBy::Institution) && BY_INSTITUTION.contains(&kind);
    let repayment = request.started_by == Some(RiskStartedBy::Mandate) && kind == "loan_repayment";
    match request.kind {
        RiskDecisionKind::NewPayee
        | RiskDecisionKind::PhoneChange
        | RiskDecisionKind::CardOnline => true,
        RiskDecisionKind::LimitChange => request
            .action
            .as_ref()
            .is_none_or(|a| a.as_str() != "lift_stop"),
        other => moves_money(other) && !institution && !repayment,
    }
}

/// Step 1. Returns whether a stop of the person is active.
pub(crate) async fn protection(
    tx: &mut Tx<'_>,
    settings: &Settings,
    request: &DecideRequest,
    act: &Act,
    found: &Gathered,
    against: &mut Vec<Against>,
    not_before: &mut Option<Instant>,
) -> Result<bool, Fault> {
    let persons = act.subjects();
    let rows = tx.all::<Protections>((&persons,)).await?;
    let stoppable = stoppable(request);
    let mut stopped = false;
    for (party, stop, trusted, above, also, choice, wait) in rows {
        if stop && stoppable {
            stopped = true;
            against.push(fixed(RiskOutcome::Refuse, "OWN_STOP"));
        }
        let protected = [&act.party, &act.owner]
            .iter()
            .any(|p| p.as_deref() == Some(&*party));
        if !protected || !moves_money(request.kind) || !stoppable {
            continue;
        }
        let first = found.first_payment != Some(false) && act.payee.is_some();
        let kind = request.r#type.as_ref().map_or("", |c| c.as_str());
        let abroad = request
            .destination_country
            .as_ref()
            .is_some_and(|c| c.as_str() != settings.home_country);
        let has = |word: &str| also.iter().any(|a| a == word);
        let met = (above.is_none() && also.is_empty())
            || above
                .zip(request.amount)
                .is_some_and(|(a, m)| m.minor_units() > a)
            || (has("first_payment") && first)
            || (has("cash_out") && kind == "cash_out")
            || (has("abroad") && abroad);
        if met && trusted.is_some_and(|t| !act.approvers.contains(&t)) {
            against.push(fixed(RiskOutcome::Challenge, "SECOND_PERSON"));
        }
        if first && choice == "off" {
            against.push(fixed(RiskOutcome::Refuse, "NEW_PAYEES_OFF"));
        } else if first && choice == "wait" {
            let wait = core::time::Duration::from_secs(wait.unsigned_abs());
            let until = At(found.now).later(wait).0;
            *not_before = Some(not_before.map_or(until, |n| n.max(until)));
        }
    }
    Ok(stopped)
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The review by two staff members (`MKT-014`).

use std::collections::BTreeSet;

use kit_contract::Admitted;
use kit_db::Tx;

use crate::module::two_staff;
use crate::once::Once;
use crate::queries::{LockVersion, Review};
use crate::{
    Fault, MarketModule, MarketReviewDecision, MarketVersionState, ReviewVersionRequest,
    ReviewVersionResponse, op,
};

/// Items of the checklist of §2.2.
const ITEMS: usize = 8;

/// The checklist as it is stored. An approval needs every item, once, passed; a rejection
/// needs its reasons.
fn checklist(request: &ReviewVersionRequest) -> Result<Vec<String>, Fault> {
    let mut seen = BTreeSet::new();
    let once = request
        .checklist
        .iter()
        .all(|item| seen.insert(item.item.code()));
    let complete = once && seen.len() == ITEMS && request.checklist.iter().all(|i| i.passed);
    match request.decision {
        MarketReviewDecision::Approve if !complete || !request.reason_codes.is_empty() => {
            return Err(Fault::invalid("checklist"));
        }
        MarketReviewDecision::Reject if !once || request.reason_codes.is_empty() => {
            return Err(Fault::invalid("reason_codes"));
        }
        _ => {}
    }
    Ok(request
        .checklist
        .iter()
        .map(|item| {
            let result = if item.passed { "pass" } else { "fail" };
            format!("{}:{result}", item.item.code())
        })
        .collect())
}

impl MarketModule {
    pub(crate) async fn review(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ReviewVersion>,
        request: &ReviewVersionRequest,
    ) -> Result<ReviewVersionResponse, Fault> {
        let (staff, second) = two_staff(admitted)?;
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let app = request.mini_app_id.to_string();
        let number = i32::try_from(request.version_number).map_err(|_| Fault::changed())?;
        let row = tx.optional::<LockVersion>((&app, number)).await?;
        let (state, revision, artifact, _) = row.ok_or(Fault::changed())?;
        // A decision counts only for what the reviewers have seen.
        let seen = u32::try_from(revision).ok() == Some(request.revision)
            && artifact == request.artifact.to_string();
        if state != "testing" || !seen {
            return Err(Fault::changed());
        }
        let items = checklist(request)?;
        let items: Vec<&str> = items.iter().map(String::as_str).collect();
        let reasons: Vec<&str> = request
            .reason_codes
            .iter()
            .map(kit_contract::Code::as_str)
            .collect();
        let state = match request.decision {
            MarketReviewDecision::Approve => MarketVersionState::Approved,
            MarketReviewDecision::Reject => MarketVersionState::Draft,
        };
        let values = (
            &*app,
            number,
            state.code(),
            &*staff,
            &*second,
            &items[..],
            &reasons[..],
        );
        tx.run::<Review>(values).await?;
        let answer = ReviewVersionResponse { state };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }
}

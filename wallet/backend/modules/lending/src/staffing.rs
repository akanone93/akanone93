// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `lending.DecideApplication` (LND-027, LND-110).

use std::sync::Arc;

use kit_contract::{Admitted, Approval};
use kit_db::{Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::StaffId;
use kit_money::Money;

use crate::application::{changed, unchanged};
use crate::deciding::{Decided, Record, apply, decision_row, record};
use crate::decision::{Outcome, Verdict, affordable};
use crate::fault::Fault;
use crate::once::Once;
use crate::products::in_range;
use crate::row::Row;
use crate::{
    DecideApplicationRequest, DecideApplicationResponse, LendingDecisionChoice, LendingError,
    LendingModule, op,
};

impl LendingModule {
    /// Nobody decides the own case or that of a related person (LND-110).
    async fn unrelated(&self, row: &Row, staff: StaffId) -> Result<(), Fault> {
        for party in [&row.borrower, &row.party_id] {
            let party = kit_ids::PartyId::parse(party).map_err(|_| Fault::Damaged)?;
            self.boundaries.step_boundary(Boundary::new(
                "lending.DecideApplication",
                "related",
                Moment::BeforeSending,
            ));
            match self.outside.staff.related(staff, party).await {
                Some(false) => {}
                Some(true) => return Err(LendingError::OwnOrRelatedCase.into()),
                None => return Err(Fault::down()),
            }
        }
        Ok(())
    }

    async fn within_limit(&self, staff: StaffId, amount: i64) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "lending.DecideApplication",
            "limit",
            Moment::BeforeSending,
        ));
        match self.outside.staff.limit(staff).await {
            Some(limit) if amount <= limit => Ok(()),
            Some(_) => Err(LendingError::StaffLimit.into()),
            None => Err(Fault::down()),
        }
    }

    /// An approval by staff: inside the product, the limits of the role, of the person and
    /// across loans, and with a second signature above the product limit.
    async fn approval(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecideApplication>,
        request: &DecideApplicationRequest,
        row: &Row,
        signers: (StaffId, Option<StaffId>),
    ) -> Result<Record, Fault> {
        let terms = self.terms().await?;
        let product = terms.version(&row.product_code, row.product_version);
        let product = product.ok_or(LendingError::ProductNotAvailable)?.clone();
        let amount = request.amount.or(row.money()?).ok_or(Fault::Damaged)?;
        let term = request.term.or(row.term).ok_or(Fault::Damaged)?;
        in_range(&product, Some(amount), Some(term))?;
        let amount = amount.minor_units();
        if amount > product.single_decision_max {
            let both = [Approval::FourEyes, Approval::Reason];
            admitted.demand(&both).map_err(Fault::General)?;
        }
        self.within_limit(signers.0, amount).await?;
        if let Some(second) = signers.1 {
            self.within_limit(second, amount).await?;
        }
        let inputs = self
            .gather(ctx, row, &product, &terms, (amount, term))
            .await?;
        if inputs.assessment.is_none() {
            return Err(Fault::down());
        }
        let fits = affordable(&inputs, &product).unwrap_or(0);
        if fits < amount {
            return Err(LendingError::AmountOrTermOutOfRange {
                amount_min: Money::new(product.currency, product.amount_min),
                amount_max: Money::new(product.currency, fits),
                term_min: product.term_min,
                term_max: product.term_max,
            }
            .into());
        }
        let ask = (amount, term, &*inputs.payout);
        let offer = self.offer_for(row, &product, &terms, ask).await?;
        let offer = offer.ok_or_else(Fault::down)?;
        let outcome = Outcome {
            verdict: Verdict::Approve,
            amount: Some(amount),
            reasons: vec![request.reason_code.as_str().to_owned()],
        };
        let decided = Decided {
            inputs: &inputs,
            outcome: &outcome,
            term,
            by: &signers.0.to_string(),
            second: signers.1.map(|s| s.to_string()),
            note: request.note_ref.as_ref().map(ToString::to_string),
        };
        let decision = Some(decision_row(row, &decided)?);
        let mut row = row.clone();
        apply(&mut row, &outcome, terms.policy.reason_count);
        Ok(Record {
            row,
            decision,
            offer: Some(offer),
        })
    }

    pub(crate) async fn decide_by_staff(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecideApplication>,
        request: &DecideApplicationRequest,
        once: &Once,
    ) -> Result<DecideApplicationResponse, Fault> {
        let signed = admitted.evidence().signed();
        let signed = signed.ok_or(Fault::General(GeneralError::NotAllowed))?;
        let signers = (signed.staff(), signed.second());
        let row = self.load(ctx, request.application_id).await?;
        unchanged(&row, request.etag.as_ref())?;
        if row.state != "review" && row.state != "checking" {
            return Err(changed());
        }
        self.unrelated(&row, signers.0).await?;
        if let Some(second) = signers.1 {
            self.unrelated(&row, second).await?;
        }
        let mut next = row.clone();
        let made = match request.choice {
            LendingDecisionChoice::Approve => {
                self.approval(ctx, admitted, request, &row, signers).await?
            }
            LendingDecisionChoice::Refuse => {
                "refused".clone_into(&mut next.state);
                next.reason_codes = vec![request.reason_code.as_str().to_owned()];
                Record {
                    row: next,
                    decision: None,
                    offer: None,
                }
            }
            LendingDecisionChoice::AskDocuments => {
                if request.document_codes.is_empty() {
                    return Err(Fault::invalid("documentCodes"));
                }
                "waiting_documents".clone_into(&mut next.state);
                let codes = request.document_codes.iter();
                next.missing_documents = codes.map(|c| c.as_str().to_owned()).collect();
                Record {
                    row: next,
                    decision: None,
                    offer: None,
                }
            }
        };
        self.boundaries.step_boundary(Boundary::new(
            "lending.DecideApplication",
            "record",
            Moment::BeforeChange,
        ));
        let made = Arc::new(made);
        let answer = ctx
            .transaction_boxed(Cause::operation("lending.DecideApplication"), |tx| {
                let (made, once) = (Arc::clone(&made), once.clone());
                Box::pin(async move {
                    if let Some(first) = once.first(tx).await? {
                        return Ok::<_, Fault>(first);
                    }
                    let row = record(tx, &made).await?;
                    let answer = DecideApplicationResponse {
                        application: row.shown()?,
                    };
                    once.keep(tx, &answer).await?;
                    Ok(answer)
                })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.DecideApplication",
            "answer",
            Moment::AfterChange,
        ));
        Ok(answer)
    }
}

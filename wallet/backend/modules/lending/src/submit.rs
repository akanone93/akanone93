// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `lending.SubmitApplication` and the checks that follow it (LND-013..016, LND-019).

use kit_contract::{Code, Principal};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_money::Money;

use crate::access::Wish;
use crate::application::{changed, saved, unchanged};
use crate::fault::Fault;
use crate::once::Once;
use crate::ports::{RiskAnswer, RiskAsk};
use crate::queries::InsertNotice;
use crate::row::{ALL_STEPS, Row};
use crate::{
    LendingApplicationReceived, LendingError, LendingEvent, LendingModule, LendingRefused,
    SubmitApplicationRequest, SubmitApplicationResponse,
};

/// Where the checks lead.
#[derive(Clone)]
enum Outcome {
    /// Everything is there: the decision is made of it.
    Checking,
    /// These documents are missing or unreadable.
    Waiting(Vec<String>),
    /// A person looks, for this reason.
    Review(&'static str),
    /// Refused by risk.
    Refused,
}

/// The consent for the report of the bureau and for the use of movements.
const BUREAU: &str = "bureau_request";
const HISTORY: &str = "credit_assessment";

async fn tell_received(tx: &mut Tx<'_>, row: &Row) -> Result<(), Fault> {
    let event = LendingEvent::ApplicationReceived(LendingApplicationReceived {
        application_id: row.id()?,
        party_id: row.borrower()?,
        product_code: Code::parse(&row.product_code).map_err(|_| Fault::Damaged)?,
    });
    kit_events::write(tx, &row.id, &event).await?;
    Ok(())
}

async fn tell_refused(tx: &mut Tx<'_>, row: &Row) -> Result<(), Fault> {
    let reasons = row.reason_codes.iter().map(|c| Code::parse(c));
    let event = LendingEvent::Refused(LendingRefused {
        application_id: row.id()?,
        party_id: row.borrower()?,
        reason_codes: reasons
            .collect::<Result<_, _>>()
            .map_err(|_| Fault::Damaged)?,
    });
    kit_events::write(tx, &row.id, &event).await?;
    Ok(())
}

/// `submitted` to `checking` and on, in one transaction.
async fn conclude(
    tx: &mut Tx<'_>,
    row: &Row,
    outcome: &Outcome,
    once: &Once,
) -> Result<SubmitApplicationResponse, Fault> {
    if let Some(first) = once.first(tx).await? {
        return Ok(first);
    }
    let mut row = row.clone();
    "checking".clone_into(&mut row.state);
    row.missing_documents = Vec::new();
    row = saved(tx, &row).await?;
    match outcome {
        Outcome::Checking => {}
        Outcome::Waiting(missing) => {
            "waiting_documents".clone_into(&mut row.state);
            row.missing_documents.clone_from(missing);
        }
        Outcome::Review(reason) => {
            "review".clone_into(&mut row.state);
            row.reason_codes = vec![(*reason).to_owned()];
        }
        Outcome::Refused => {
            "refused".clone_into(&mut row.state);
            row.reason_codes = vec!["safety".to_owned()];
        }
    }
    if !matches!(outcome, Outcome::Checking) {
        row = saved(tx, &row).await?;
    }
    match outcome {
        Outcome::Waiting(missing) => {
            let documents = serde_json::to_string(missing).map_err(|_| Fault::Damaged)?;
            tx.run::<InsertNotice>((&row.id, row.version, &documents))
                .await?;
        }
        Outcome::Refused => tell_refused(tx, &row).await?,
        _ => {}
    }
    let answer = SubmitApplicationResponse {
        application: row.shown()?,
    };
    once.keep(tx, &answer).await?;
    Ok(answer)
}

impl LendingModule {
    async fn consent(&self, row: &Row, purpose: &'static str) -> Result<Option<bool>, Fault> {
        let borrower = row.borrower()?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.SubmitApplication",
            "consent",
            Moment::BeforeSending,
        ));
        Ok(self.outside.consent.given(borrower, purpose).await)
    }

    async fn missing(&self, row: &Row) -> Result<Vec<String>, Fault> {
        let borrower = row.borrower()?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.SubmitApplication",
            "documents",
            Moment::BeforeSending,
        ));
        let parties = &self.outside.parties;
        let missing = parties
            .missing_documents(borrower, &row.product_code, &row.document_refs)
            .await;
        missing.ok_or_else(Fault::down)
    }

    async fn risk(&self, row: &Row, amount: Money) -> Result<Option<RiskAnswer>, Fault> {
        let ask = RiskAsk {
            borrower: row.borrower()?,
            application: row.id()?,
            amount,
        };
        self.boundaries.step_boundary(Boundary::new(
            "lending.SubmitApplication",
            "risk",
            Moment::BeforeSending,
        ));
        Ok(self.outside.risk.decide(ask).await)
    }

    /// Movements of the party are read only with consent to their assessment (LND-015).
    async fn history(&self, row: &Row) -> Result<Option<&'static str>, Fault> {
        if self.consent(row, HISTORY).await? != Some(true) {
            return Ok(Some("no_history_consent"));
        }
        let borrower = row.borrower()?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.SubmitApplication",
            "history",
            Moment::BeforeSending,
        ));
        let read = self.outside.history.read(borrower).await;
        Ok(read.is_none().then_some("history_unanswered"))
    }

    /// The bureau is asked only after consent says yes (LND-013). An answer that does not come
    /// leads to a person, never to a yes or a no.
    async fn checks(&self, row: &Row) -> Result<Outcome, Fault> {
        match self.consent(row, BUREAU).await? {
            Some(true) => {}
            Some(false) => return Err(LendingError::BureauConsentRequired.into()),
            None => return Err(Fault::down()),
        }
        let missing = self.missing(row).await?;
        if !missing.is_empty() {
            return Ok(Outcome::Waiting(missing));
        }
        let amount = row.money()?.ok_or(Fault::Damaged)?;
        let risk = self.risk(row, amount).await?;
        if risk == Some(RiskAnswer::Refuse) {
            return Ok(Outcome::Refused);
        }
        let history = self.history(row).await?;
        let (application, borrower) = (row.id()?, row.borrower()?);
        self.boundaries.step_boundary(Boundary::new(
            "lending.SubmitApplication",
            "bureau",
            Moment::BeforeSending,
        ));
        let report = self
            .outside
            .bureau
            .request_report(application, borrower)
            .await;
        let reason = match (risk, report) {
            (Some(RiskAnswer::Allow), Some(())) => history,
            (Some(RiskAnswer::Allow), None) => Some("bureau_unanswered"),
            _ => Some("risk_review"),
        };
        Ok(reason.map_or(Outcome::Checking, Outcome::Review))
    }

    /// `started` to `submitted`, with its event.
    async fn mark_submitted(&self, ctx: &mut Context, row: &Row) -> Result<(), Fault> {
        let mut row = row.clone();
        "submitted".clone_into(&mut row.state);
        row.data_confirmed = true;
        self.boundaries.step_boundary(Boundary::new(
            "lending.SubmitApplication",
            "submitted",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("lending.SubmitApplication"), |tx| {
            let row = row.clone();
            Box::pin(async move {
                // Another call with the same intention may have been first.
                if row.save(tx).await? {
                    tell_received(tx, &row).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    pub(crate) async fn submit(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        request: &SubmitApplicationRequest,
        once: &Once,
    ) -> Result<SubmitApplicationResponse, Fault> {
        let id = request.application_id;
        let (_, mut row) = self.mine(ctx, principal, id, Wish::Change).await?;
        if !request.data_use_confirmed {
            return Err(Fault::invalid("dataUseConfirmed"));
        }
        match row.state.as_str() {
            "started" => {
                unchanged(&row, request.etag.as_ref())?;
                if row.saved_steps != ALL_STEPS {
                    return Err(Fault::invalid("step"));
                }
                self.mark_submitted(ctx, &row).await?;
                row = self.load(ctx, id).await?;
            }
            // Left here by a stop or a missing consent: the content cannot have changed.
            "submitted" => {}
            "waiting_documents" => unchanged(&row, request.etag.as_ref())?,
            _ => return Err(changed()),
        }
        if !matches!(row.state.as_str(), "submitted" | "waiting_documents") {
            return Err(changed());
        }
        let outcome = self.checks(&row).await?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.SubmitApplication",
            "conclude",
            Moment::BeforeChange,
        ));
        let answer = ctx
            .transaction_boxed(Cause::operation("lending.SubmitApplication"), |tx| {
                let (row, outcome, once) = (row.clone(), outcome.clone(), once.clone());
                Box::pin(async move { conclude(tx, &row, &outcome, &once).await })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.SubmitApplication",
            "answer",
            Moment::AfterChange,
        ));
        Ok(answer)
    }
}

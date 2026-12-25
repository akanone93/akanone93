// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The decision of the system and of staff, and the review of a refusal (LND-020..027,
//! LND-110).

use std::sync::Arc;

use kit_contract::{Admitted, Approval, Code, PersonalText};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_events::write;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApplicationId, Instant, StaffId};
use kit_money::Money;

use crate::access::{Borrower, Wish};
use crate::application::{changed, owns, read, saved, unchanged};
use crate::decision::{Inputs, Outcome, Score, Verdict, affordable, decide};
use crate::fault::Fault;
use crate::offer::{Ask, Draft, Offer, draft, first_due_days};
use crate::once::Once;
use crate::product::{Product, Terms};
use crate::products::in_range;
use crate::queries::{
    InsertDecision, InsertNotice, InsertOffer, InsertReview, LockBorrower, OpenApplication,
    ReadApplication, ReadDecision, ReadOffer, ReviewOf, ToDecide,
};
use crate::row::{ALL_STEPS, Row};
use crate::{
    DecideApplicationRequest, DecideApplicationResponse, LendingDecisionChoice,
    LendingDecisionInput, LendingError, LendingEvent, LendingModule, LendingOffer,
    LendingOfferMade, LendingRefused, RequestReviewRequest, RequestReviewResponse, exposure, op,
};

/// How many are decided in one call.
const PAGE: i64 = 100;

/// What one decision writes.
#[derive(Clone)]
struct Record {
    /// The application with its new state.
    row: Row,
    /// The row of the decision; none where staff only refuse or ask for documents.
    decision: Option<String>,
    offer: Option<String>,
}

/// Who decided and on what.
struct Decided<'a> {
    inputs: &'a Inputs,
    outcome: &'a Outcome,
    term: u32,
    by: &'a str,
    second: Option<String>,
    note: Option<String>,
}

fn decision_row(row: &Row, decided: &Decided<'_>) -> Result<String, Fault> {
    let approved = decided.outcome.verdict == Verdict::Approve;
    let found = decided.inputs.assessment.as_ref();
    let reference = found.and_then(|a| match &a.score {
        Score::Given { reference, .. } => Some(reference.clone()),
        Score::NotConfigured | Score::Unanswered => None,
    });
    let inputs = serde_json::to_value(decided.inputs).map_err(|_| Fault::Damaged)?;
    let value = serde_json::json!({
        "application_id": row.id,
        "application_version": row.version,
        "inputs": inputs,
        "rule_version": decided.inputs.policy.version,
        "product_version": row.product_version,
        "score_reference": reference,
        "result": decided.outcome.verdict.word(),
        "approved_amount": decided.outcome.amount.filter(|_| approved),
        "approved_term": approved.then_some(decided.term),
        "reasons": decided.outcome.reasons,
        "decided_by": decided.by,
        "second_by": decided.second,
        "note_ref": decided.note,
    });
    Ok(value.to_string())
}

/// Writes a decision with its state, offer and event, over the version that was read.
async fn record(tx: &mut Tx<'_>, made: &Record) -> Result<Row, Fault> {
    let borrower = &made.row.borrower;
    tx.optional::<LockBorrower>((borrower,)).await?;
    if let Some(decision) = &made.decision {
        tx.run::<InsertDecision>((decision,)).await?;
    }
    if let Some(offer) = &made.offer {
        tx.run::<InsertOffer>((offer,)).await?;
    }
    let row = saved(tx, &made.row).await?;
    if made.offer.is_some() {
        tell_offer(tx, &row).await?;
    }
    if row.state == "refused" {
        tell_refused(tx, &row).await?;
    }
    if row.state == "waiting_documents" {
        let documents =
            serde_json::to_string(&row.missing_documents).map_err(|_| Fault::Damaged)?;
        tx.run::<InsertNotice>((&row.id, row.version, &documents))
            .await?;
    }
    Ok(row)
}

async fn tell_offer(tx: &mut Tx<'_>, row: &Row) -> Result<(), Fault> {
    let found = tx.optional::<ReadOffer>((&row.id,)).await?;
    let (text, lapsed) = found.ok_or(Fault::Damaged)?;
    let offer = Offer::read(&text, lapsed)?.shown()?;
    let event = LendingEvent::OfferMade(LendingOfferMade {
        application_id: row.id()?,
        party_id: row.borrower()?,
        amount: offer.amount,
        valid_until: offer.valid_until,
    });
    write(tx, &row.id, &event).await?;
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
    write(tx, &row.id, &event).await?;
    Ok(())
}

/// Sets the state that the outcome of the rules leads to. An offer that became void can only
/// be followed by another one or end.
fn apply(row: &mut Row, outcome: &Outcome, reason_count: u8) {
    let state = match (outcome.verdict, row.state.as_str()) {
        (Verdict::Approve, _) => "offered",
        (_, "offered") => "expired",
        (Verdict::Refer, _) => "review",
        (Verdict::Refuse, _) => "refused",
    };
    state.clone_into(&mut row.state);
    row.reason_codes.clone_from(&outcome.reasons);
    if row.state == "refused" {
        row.reason_codes.truncate(usize::from(reason_count));
    }
}

fn decision_boundary(step: &'static str, moment: Moment) -> Boundary {
    Boundary::new("lending.Decision", step, moment)
}

impl LendingModule {
    /// Every value of a decision about this application for this amount and term.
    async fn gather(
        &self,
        ctx: &mut Context,
        row: &Row,
        product: &Product,
        terms: &Terms,
        asked: (i64, u32),
    ) -> Result<Inputs, Fault> {
        let borrower = row.borrower()?;
        let facts = self.facts(borrower).await?;
        self.boundaries
            .step_boundary(decision_boundary("assess", Moment::BeforeSending));
        let assess = &self.outside.assess;
        let assessment = assess.assess(row.id()?, row.version, borrower).await;
        let now = self.outside.clock.now();
        let payout = self.outside.calendar.date_of(now).ok_or_else(Fault::down)?;
        let (own, used) = self.owed(ctx, row, product).await?;
        Ok(Inputs {
            policy: terms.policy.clone(),
            assessment,
            age: facts.age,
            level: facts.level,
            own_instalments: own,
            free: exposure::rest(terms, product, used)?,
            asked: asked.0,
            term: asked.1,
            payout: payout.to_string(),
            first_due_days: first_due_days(terms),
        })
    }

    /// Makes the offer with its documents; nothing where the documents are not made yet.
    async fn offer_for(
        &self,
        row: &Row,
        product: &Product,
        terms: &Terms,
        ask: (i64, u32, &str),
    ) -> Result<Option<String>, Fault> {
        let calendar = &self.outside.calendar;
        let ask = Ask {
            application: &row.id,
            amount: ask.0,
            term: ask.1,
            payout: crate::offer::date(ask.2)?,
        };
        let made: Draft = draft(product, terms, &ask, |d| calendar.business(d))
            .ok_or(LendingError::ProductNotAvailable)?;
        let mut value = serde_json::to_value(&made).map_err(|_| Fault::Damaged)?;
        let content = serde_json::json!({
            "offer": value, "product": product.code, "product_version": product.version,
            "language": row.language, "payout_target": row.payout_target,
        })
        .to_string();
        self.boundaries
            .step_boundary(decision_boundary("documents", Moment::BeforeSending));
        let documents = &self.outside.documents;
        let written = documents.make(row.id()?, &row.language, &content).await;
        let Some(written) = written else {
            return Ok(None);
        };
        let fields = value.as_object_mut().ok_or(Fault::Damaged)?;
        for (name, text) in [
            ("content", content),
            ("fact_sheet_ref", written.fact_sheet_ref),
            ("contract_ref", written.contract_ref),
        ] {
            fields.insert(name.to_owned(), text.into());
        }
        Ok(Some(value.to_string()))
    }

    async fn store(&self, ctx: &mut Context, made: Record) -> Result<(), Fault> {
        self.boundaries
            .step_boundary(decision_boundary("record", Moment::BeforeChange));
        let made = Arc::new(made);
        ctx.transaction_boxed(Cause::operation("lending.Decide"), |tx| {
            let made = Arc::clone(&made);
            Box::pin(async move { record(tx, &made).await.map(drop) })
        })
        .await
    }

    /// The decision of the system about one application that waits for it.
    async fn decide_one(&self, ctx: &mut Context, id: ApplicationId) -> Result<(), Fault> {
        let mut row = self.load(ctx, id).await?;
        if !matches!(row.state.as_str(), "checking" | "offered") {
            return Ok(());
        }
        let terms = self.terms().await?;
        let product = terms.version(&row.product_code, row.product_version);
        let product = product.ok_or(LendingError::ProductNotAvailable)?.clone();
        let asked = row.amount.zip(row.term).ok_or(Fault::Damaged)?;
        let inputs = self.gather(ctx, &row, &product, &terms, asked).await?;
        let outcome = decide(&inputs, &product);
        let offer = match outcome.amount {
            Some(amount) => {
                let ask = (amount, asked.1, &*inputs.payout);
                let made = self.offer_for(&row, &product, &terms, ask).await?;
                // Without its documents there is no offer; it is decided again later.
                let Some(made) = made else { return Ok(()) };
                Some(made)
            }
            None => None,
        };
        let decided = Decided {
            inputs: &inputs,
            outcome: &outcome,
            term: asked.1,
            by: "system",
            second: None,
            note: None,
        };
        let decision = Some(decision_row(&row, &decided)?);
        apply(&mut row, &outcome, terms.policy.reason_count);
        self.store(
            ctx,
            Record {
                row,
                decision,
                offer,
            },
        )
        .await
    }

    /// Decides the applications that wait for it, a page at a time. It may run again at any
    /// time; one that cannot be decided now stays.
    pub(crate) async fn decide_waiting(&self, ctx: &mut Context) -> Result<(), Fault> {
        let waiting = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<ToDecide>((PAGE,)).await?) })
            })
            .await?;
        let mut first = Ok(());
        for (id,) in waiting {
            let id = ApplicationId::parse(&id).map_err(|_| Fault::Damaged)?;
            let done = self.decide_one(ctx, id).await;
            first = first.and(done);
        }
        first
    }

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

    /// A person looks at a refusal: a new application in `review` with the same content.
    pub(crate) async fn review(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RequestReview>,
        request: &RequestReviewRequest,
    ) -> Result<RequestReviewResponse, Fault> {
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let who = Borrower::of(admitted.principal())?;
        self.check_right(who, Wish::Change).await?;
        let id = request.application_id.to_string();
        let found = tx.optional::<ReadApplication>((&id,)).await?;
        let (text, lapsed) = found.ok_or_else(Fault::not_found)?;
        let old = Row::read(&text, lapsed)?;
        if !owns(who, &old) {
            return Err(Fault::not_found());
        }
        let terms = self.terms().await?;
        tx.optional::<LockBorrower>((&old.borrower,)).await?;
        let days = i32::from(terms.review_days);
        let (in_time, asked) = tx
            .optional::<ReviewOf>((&id, days))
            .await?
            .unwrap_or_default();
        if old.state != "refused" || asked || !in_time {
            return Err(changed());
        }
        let open = tx.optional::<OpenApplication>((&old.borrower, &old.product_code));
        if let Some((open,)) = open.await? {
            let open = ApplicationId::parse(&open).map_err(|_| Fault::Damaged)?;
            return Err(LendingError::ApplicationOpen {
                application_id: open,
            }
            .into());
        }
        let new = ApplicationId::new(&*self.outside.clock, &*self.outside.random).to_string();
        tx.run::<InsertReview>((&id, &new)).await?;
        let mut row = read(tx, &new).await?;
        row.amount = old.amount;
        row.term = old.term;
        row.purpose_code = old.purpose_code;
        row.payout_target = old.payout_target;
        row.answers = old.answers;
        row.document_refs = old.document_refs;
        row.saved_steps = ALL_STEPS;
        row.data_confirmed = true;
        for state in ["started", "submitted", "checking", "review"] {
            state.clone_into(&mut row.state);
            row.reason_codes = Vec::new();
            row = saved(tx, &row).await?;
        }
        let answer = RequestReviewResponse {
            application: row.shown()?,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn offer_of(
        &self,
        ctx: &mut Context,
        id: &str,
    ) -> Result<Option<LendingOffer>, Fault> {
        let id = id.to_owned();
        let found = ctx
            .read_boxed(|rx| {
                let id = id.clone();
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<ReadOffer>((&id,)).await?) })
            })
            .await?;
        let offer = found.map(|(text, lapsed)| Offer::read(&text, lapsed)?.shown());
        offer.transpose()
    }

    /// The inputs of the latest decision, as staff see them (LND-023).
    pub(crate) async fn inputs_of(
        &self,
        ctx: &mut Context,
        id: &str,
    ) -> Result<Vec<LendingDecisionInput>, Fault> {
        let id = id.to_owned();
        let found = ctx
            .read_boxed(|rx| {
                let id = id.clone();
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<ReadDecision>((&id,)).await?) })
            })
            .await?;
        let Some((text, at)) = found else {
            return Ok(Vec::new());
        };
        let inputs: Inputs = serde_json::from_str(&text).map_err(|_| Fault::Damaged)?;
        let at = Instant::parse(&at).map_err(|_| Fault::Damaged)?;
        shown_inputs(&inputs, at)
    }
}

fn shown_inputs(inputs: &Inputs, at: Instant) -> Result<Vec<LendingDecisionInput>, Fault> {
    let mut all = vec![
        ("age", inputs.age.map(i64::from), "parties"),
        ("level", Some(i64::from(inputs.level)), "parties"),
        ("own_instalments", Some(inputs.own_instalments), "lending"),
        ("exposure_free", Some(inputs.free), "lending"),
    ];
    if let Some(found) = &inputs.assessment {
        let score = match found.score {
            Score::Given { value, .. } => Some(value),
            Score::NotConfigured | Score::Unanswered => None,
        };
        all.extend([
            (
                "months_as_customer",
                Some(i64::from(found.months_as_customer)),
                "accounts",
            ),
            ("income", Some(found.income), "accounts"),
            ("spending", Some(found.spending), "accounts"),
            (
                "instalments_elsewhere",
                Some(found.elsewhere),
                "credit_bureau",
            ),
            (
                "bureau_defaults",
                found.bureau_defaults.map(i64::from),
                "credit_bureau",
            ),
            ("party_rating", Some(i64::from(found.rating)), "parties"),
            ("score", score, "scoring"),
        ]);
    }
    let code = |text: &str| Code::parse(text).map_err(|_| Fault::Damaged);
    all.into_iter()
        .map(|(name, value, source)| {
            Ok(LendingDecisionInput {
                code: code(name)?,
                value: PersonalText::new(value.map_or_else(String::new, |v| v.to_string())),
                source_code: code(source)?,
                at,
            })
        })
        .collect()
}

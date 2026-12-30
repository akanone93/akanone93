// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `lending.StartApplication`, `SaveStep` and `WithdrawApplication`.

use kit_contract::{Admitted, Code, Declared, Principal, Wire};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::ApplicationId;

use crate::access::{Borrower, Way, Wish};
use crate::fault::Fault;
use crate::once::Once;
use crate::product::{Product, Terms};
use crate::products::{allow, data_uses, in_range};
use crate::queries::ReadApplication;
use crate::queries::{ExpireLapsed, InsertApplication, LockBorrower, OpenApplication};
use crate::row::{Row, stored};
use crate::{
    LendingError, LendingModule, LendingStep, SaveStepRequest, SaveStepResponse,
    StartApplicationRequest, StartApplicationResponse, WithdrawApplicationRequest,
    WithdrawApplicationResponse, exposure,
};

/// The most answers and the most documents of an application.
const MOST: usize = 100;

/// What a new application is made of.
struct New {
    id: ApplicationId,
    who: Borrower,
    product: Product,
    terms: std::sync::Arc<Terms>,
    text: String,
}

pub(crate) const fn changed() -> Fault {
    Fault::General(GeneralError::ChangedMeanwhile)
}

/// Refuses a version that the caller has read before another change.
pub(crate) fn unchanged(row: &Row, etag: Option<&Code>) -> Result<(), Fault> {
    if etag.is_none_or(|etag| etag.as_str() == row.version.to_string()) {
        return Ok(());
    }
    Err(changed())
}

pub(crate) async fn read(tx: &mut Tx<'_>, id: &str) -> Result<Row, Fault> {
    let found = tx.optional::<ReadApplication>((id,)).await?;
    let (text, lapsed) = found.ok_or_else(Fault::not_found)?;
    Row::read(&text, lapsed)
}

pub(crate) fn owns(who: Borrower, row: &Row) -> bool {
    let acting = who.acting_for.map(|p| p.to_string());
    row.borrower == who.id().to_string()
        && row.acting_for == acting
        && (acting.is_some() || row.party_id == who.person.to_string())
}

impl LendingModule {
    /// The answer that the key already has, if it has one.
    pub(crate) async fn peek<A: Wire + Send + 'static>(
        &self,
        ctx: &mut Context,
        once: &Once,
    ) -> Result<Option<A>, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "lending.Application",
            "key",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("lending.ReadKey"), |tx| {
            let once = once.clone();
            Box::pin(async move { once.first(tx).await })
        })
        .await
    }

    /// Runs a change once for its key: a repeat, also one that meets the first one half way,
    /// gets the first answer.
    pub(crate) async fn once<O, A>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        request: &O::Request,
        work: impl AsyncFnOnce(&mut Context, &Once) -> Result<A, Fault>,
    ) -> Result<A, Fault>
    where
        O: Declared,
        A: Wire + Send + 'static,
    {
        let once = Once::of(admitted, request)?;
        if let Some(first) = self.peek(ctx, &once).await? {
            return Ok(first);
        }
        match work(ctx, &once).await {
            Ok(answer) => Ok(answer),
            Err(fault) => match self.peek(ctx, &once).await? {
                Some(first) => Ok(first),
                None => Err(fault),
            },
        }
    }

    /// An application of the caller. That of somebody else is as if it did not exist.
    pub(crate) async fn mine(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        id: ApplicationId,
        wish: Wish,
    ) -> Result<(Borrower, Row), Fault> {
        let who = Borrower::of(principal)?;
        self.check_right(who, wish).await?;
        let row = self.load(ctx, id).await?;
        if !owns(who, &row) {
            return Err(Fault::not_found());
        }
        Ok((who, row))
    }

    pub(crate) async fn load(&self, ctx: &mut Context, id: ApplicationId) -> Result<Row, Fault> {
        let id = id.to_string();
        let found = ctx
            .read_boxed(|rx| {
                let id = id.clone();
                Box::pin(
                    async move { Ok::<_, Fault>(rx.optional::<ReadApplication>((&id,)).await?) },
                )
            })
            .await?;
        let (text, lapsed) = found.ok_or_else(Fault::not_found)?;
        Row::read(&text, lapsed)
    }

    fn new_row(
        &self,
        who: Borrower,
        product: &Product,
        way: &Way,
        terms: &Terms,
        language: &str,
    ) -> (ApplicationId, String) {
        let id = ApplicationId::new(&*self.outside.clock, &*self.outside.random);
        let text = serde_json::json!({
            "id": id.to_string(),
            "borrower": who.id().to_string(),
            "party_id": who.person.to_string(),
            "acting_for": who.acting_for.map(|p| p.to_string()),
            "product_code": product.code,
            "product_version": product.version,
            "currency": product.currency.code(),
            "channel": way.channel,
            "language": language,
            "lifetime_days": terms.lifetime_days,
        });
        (id, text.to_string())
    }

    pub(crate) async fn start(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        request: &StartApplicationRequest,
        once: &Once,
    ) -> Result<StartApplicationResponse, Fault> {
        let who = Borrower::of(principal)?;
        self.check_right(who, Wish::Change).await?;
        let terms = self.terms().await?;
        let product = terms.current(request.product_code.as_str());
        let product = product.ok_or(LendingError::ProductNotAvailable)?.clone();
        let way = self.way(principal).await?;
        allow(&terms, &product, &way)?;
        if let Some((condition, step)) = self.obstacle(who, &product, &terms).await? {
            return Err(LendingError::NotEligible {
                condition: Code::parse(condition).map_err(|_| Fault::Damaged)?,
                next_step: Code::parse(step).map_err(|_| Fault::Damaged)?,
            }
            .into());
        }
        let language = request.language.as_str();
        let (id, text) = self.new_row(who, &product, &way, &terms, language);
        let new = std::sync::Arc::new(New {
            id,
            who,
            product,
            terms,
            text,
        });
        self.boundaries.step_boundary(Boundary::new(
            "lending.StartApplication",
            "insert",
            Moment::BeforeChange,
        ));
        let answer = ctx
            .transaction_boxed(Cause::operation("lending.StartApplication"), |tx| {
                let (new, once) = (new.clone(), once.clone());
                Box::pin(async move { insert(tx, &new, &once).await })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.StartApplication",
            "answer",
            Moment::AfterChange,
        ));
        Ok(answer)
    }
}

async fn insert(
    tx: &mut Tx<'_>,
    new: &New,
    once: &Once,
) -> Result<StartApplicationResponse, Fault> {
    if let Some(first) = once.first(tx).await? {
        return Ok(first);
    }
    let borrower = new.who.id().to_string();
    let code = &*new.product.code;
    tx.optional::<LockBorrower>((&borrower,)).await?;
    tx.all::<ExpireLapsed>((&borrower, code)).await?;
    if let Some((open,)) = tx.optional::<OpenApplication>((&borrower, code)).await? {
        let open = ApplicationId::parse(&open).map_err(|_| Fault::Damaged)?;
        return Err(LendingError::ApplicationOpen {
            application_id: open,
        }
        .into());
    }
    let free = exposure::free(tx, &new.terms, &new.product, new.who.id()).await?;
    exposure::enough(&new.product, free)?;
    tx.run::<InsertApplication>((&new.text,)).await?;
    let row = read(tx, &new.id.to_string()).await?;
    let answer = StartApplicationResponse {
        application: row.shown()?,
        data_uses: data_uses()?,
    };
    once.keep(tx, &answer).await?;
    Ok(answer)
}

/// Whether the values of a request fit the step: nothing of another step is accepted.
fn fits(request: &SaveStepRequest) -> Result<(), Fault> {
    let asked = [
        request.amount.is_some(),
        request.term.is_some(),
        request.purpose_code.is_some(),
        request.payout_target.is_some(),
    ];
    let answers = !request.answers.is_empty();
    let documents = !request.document_refs.is_empty();
    let fits = match request.step {
        LendingStep::Request => asked.iter().all(|a| *a) && !answers && !documents,
        LendingStep::Answers => !asked.iter().any(|a| *a) && !documents,
        LendingStep::Documents => !asked.iter().any(|a| *a) && !answers,
    };
    if fits {
        Ok(())
    } else {
        Err(Fault::invalid("step"))
    }
}

fn distinct<'a>(all: impl Iterator<Item = &'a str>) -> bool {
    let mut seen = std::collections::BTreeSet::new();
    let mut count = 0_usize;
    for one in all {
        count = count.saturating_add(1);
        if !seen.insert(one) || count > MOST {
            return false;
        }
    }
    true
}

/// Writes the values of a step into the row.
fn apply(row: &mut Row, request: &SaveStepRequest, product: &Product) -> Result<(), Fault> {
    fits(request)?;
    match request.step {
        LendingStep::Request => {
            in_range(product, request.amount, request.term)?;
            row.amount = request.amount.map(kit_money::Money::minor_units);
            row.term = request.term;
            row.purpose_code = request.purpose_code.as_ref().map(|c| c.as_str().to_owned());
            let target = request.payout_target.as_ref();
            row.payout_target = target.map(|t| t.as_str().to_owned());
        }
        LendingStep::Answers => {
            let codes = request.answers.iter().map(|a| a.code.as_str());
            let known = |code: &str| product.questions.iter().any(|q| q == code);
            if !codes.clone().all(known) || !distinct(codes) {
                return Err(Fault::invalid("answers"));
            }
            row.answers = stored(&request.answers);
        }
        LendingStep::Documents => {
            let refs = request
                .document_refs
                .iter()
                .map(kit_contract::Token::as_str);
            if !distinct(refs.clone()) {
                return Err(Fault::invalid("documentRefs"));
            }
            row.document_refs = refs.map(str::to_owned).collect();
        }
    }
    let bit = crate::row::STEPS.iter().find(|(s, _)| *s == request.step);
    row.saved_steps |= bit.map_or(0, |(_, bit)| *bit);
    Ok(())
}

impl LendingModule {
    /// The payout goes only to an account that the borrower may use.
    async fn check_target(&self, who: Borrower, request: &SaveStepRequest) -> Result<(), Fault> {
        let Some(target) = &request.payout_target else {
            return Ok(());
        };
        self.boundaries.step_boundary(Boundary::new(
            "lending.SaveStep",
            "target",
            Moment::BeforeSending,
        ));
        let parties = &self.outside.parties;
        match parties.owns_target(who.id(), target.as_str()).await {
            Some(true) => Ok(()),
            Some(false) => Err(Fault::invalid("payoutTarget")),
            None => Err(Fault::down()),
        }
    }

    pub(crate) async fn save_step_of(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        request: &SaveStepRequest,
        once: &Once,
    ) -> Result<SaveStepResponse, Fault> {
        let id = request.application_id;
        let (who, mut row) = self.mine(ctx, principal, id, Wish::Change).await?;
        let waited = row.state == "waiting_documents" && request.step == LendingStep::Documents;
        if row.state != "started" && !waited {
            return Err(changed());
        }
        unchanged(&row, request.etag.as_ref())?;
        let terms = self.terms().await?;
        // The version of the start, also where a newer one is active (LND-005).
        let product = terms.version(&row.product_code, row.product_version);
        let product = product.ok_or(LendingError::ProductNotAvailable)?.clone();
        apply(&mut row, request, &product)?;
        self.check_target(who, request).await?;
        let limited = request.step == LendingStep::Request;
        self.boundaries.step_boundary(Boundary::new(
            "lending.SaveStep",
            "save",
            Moment::BeforeChange,
        ));
        let answer = ctx
            .transaction_boxed(Cause::operation("lending.SaveStep"), |tx| {
                let (once, row, terms) = (once.clone(), row.clone(), terms.clone());
                let product = product.clone();
                Box::pin(async move {
                    if let Some(first) = once.first(tx).await? {
                        return Ok::<_, Fault>(first);
                    }
                    if limited {
                        let free = exposure::free(tx, &terms, &product, who.id()).await?;
                        exposure::enough(&product, free)?;
                    }
                    if !row.save(tx).await? {
                        return Err(changed());
                    }
                    let application = read(tx, &row.id).await?.shown()?;
                    let answer = SaveStepResponse { application };
                    once.keep(tx, &answer).await?;
                    Ok(answer)
                })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.SaveStep",
            "answer",
            Moment::AfterChange,
        ));
        Ok(answer)
    }

    pub(crate) async fn withdraw(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        request: &WithdrawApplicationRequest,
        once: &Once,
    ) -> Result<WithdrawApplicationResponse, Fault> {
        let id = request.application_id;
        let (_, mut row) = self.mine(ctx, principal, id, Wish::Change).await?;
        if !row.open() {
            return Err(changed());
        }
        unchanged(&row, request.etag.as_ref())?;
        "withdrawn".clone_into(&mut row.state);
        self.boundaries.step_boundary(Boundary::new(
            "lending.WithdrawApplication",
            "withdraw",
            Moment::BeforeChange,
        ));
        let answer = ctx
            .transaction_boxed(Cause::operation("lending.WithdrawApplication"), |tx| {
                let (once, row) = (once.clone(), row.clone());
                Box::pin(async move {
                    if let Some(first) = once.first(tx).await? {
                        return Ok::<_, Fault>(first);
                    }
                    if !row.save(tx).await? {
                        return Err(changed());
                    }
                    exposure::release(tx, &row.id).await?;
                    let application = read(tx, &row.id).await?.shown()?;
                    let answer = WithdrawApplicationResponse { application };
                    once.keep(tx, &answer).await?;
                    Ok(answer)
                })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.WithdrawApplication",
            "answer",
            Moment::AfterChange,
        ));
        Ok(answer)
    }
}

pub(crate) async fn saved(tx: &mut Tx<'_>, row: &Row) -> Result<Row, Fault> {
    if !row.save(tx).await? {
        return Err(changed());
    }
    read(tx, &row.id).await
}

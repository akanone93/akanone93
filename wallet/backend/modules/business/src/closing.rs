// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Closing of the company account and change of owner (BUS-120, BUS-121).

use kit_contract::shared::closure::{
    CloseRequest, CloseResponse, ListObligationsRequest, ListObligationsResponse,
};
use kit_contract::{Admitted, EntityRef, Halt, Wire};
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;
use serde_json::{Value, json};

use crate::access::{Acting, names_of};
use crate::module::{About, whom};
use crate::module::{account_id, acting, said, tell};
use crate::once::Once;
use crate::orders::parsed;
use crate::queries::{ChangeOwners, CloseAccount, ClosureFacts, StartClosure};
use crate::{
    BusinessAccountClosed, BusinessAccountState, BusinessError, BusinessEvent, BusinessModule,
    Fault, RequestClosureRequest, RequestClosureResponse, op,
};

/// What is open: here, as the operations that end it, and elsewhere.
struct Open {
    account: String,
    here: Vec<String>,
    elsewhere: Vec<EntityRef>,
}

fn texts(value: &Value, key: &str) -> Vec<String> {
    let list = value.get(key).and_then(Value::as_array);
    let list = list.into_iter().flatten();
    list.filter_map(|one| one.as_str().map(str::to_owned))
        .collect()
}

impl BusinessModule {
    async fn facts_of(
        &self,
        ctx: &mut Context,
        organisation: PartyId,
    ) -> Result<Option<Value>, Fault> {
        let org = organisation.to_string();
        let row = ctx
            .read_boxed(|rx| {
                let org = &org;
                Box::pin(async move { rx.optional::<ClosureFacts>((org,)).await })
            })
            .await?;
        row.and_then(|row| row.0)
            .map(|text| parsed(&text))
            .transpose()
    }

    /// Asks every part. One that does not answer stops the caller: unknown is never clear.
    async fn open_of(
        &self,
        ctx: &mut Context,
        organisation: PartyId,
    ) -> Result<Option<Open>, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "business.RequestClosure",
            "check_obligations",
            Moment::BeforeChange,
        ));
        let Some(facts) = self.facts_of(ctx, organisation).await? else {
            return Ok(None);
        };
        let wallets = texts(&facts, "wallets");
        self.boundaries.step_boundary(Boundary::new(
            "business.RequestClosure",
            "check_obligations",
            Moment::BeforeSending,
        ));
        let elsewhere = self.others.obligations(organisation, &wallets).await?;
        Ok(Some(Open {
            account: said(&facts, "account").to_owned(),
            here: texts(&facts, "items"),
            elsewhere,
        }))
    }

    pub(crate) async fn do_request_closure(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RequestClosure>,
        request: RequestClosureRequest,
    ) -> Result<RequestClosureResponse, Halt<BusinessError>> {
        let record = admitted.principal().acting_for();
        let record = record.map_or_else(String::new, |w| w.whom().to_string());
        self.ask_closure(ctx, admitted, request)
            .await
            .map_err(|fault| crate::fault::halt(fault, &record))
    }

    async fn ask_closure(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RequestClosure>,
        request: RequestClosureRequest,
    ) -> Result<RequestClosureResponse, Fault> {
        let who = acting(admitted)?;
        let names = names_of::<op::RequestClosure>();
        let member = self.require(ctx, who, &names).await?;
        let once = Once::of(admitted, &request)?;
        let open = self.open_of(ctx, who.organisation).await?;
        let open = open.ok_or(Fault::not_found())?;
        if open.account != member.account {
            return Err(Fault::changed());
        }
        self.boundaries.step_boundary(Boundary::new(
            "business.RequestClosure",
            "start_closure",
            Moment::BeforeChange,
        ));
        let answer = ctx
            .transaction_boxed(Cause::operation("business.RequestClosure"), |tx| {
                let (once, open) = (&once, &open);
                Box::pin(async move { self.start_in(tx, who, once, open).await })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.RequestClosure",
            "start_closure",
            Moment::AfterChange,
        ));
        Ok(answer)
    }

    async fn start_in(
        &self,
        tx: &mut kit_db::Tx<'_>,
        who: Acting,
        once: &Once,
        open: &Open,
    ) -> Result<RequestClosureResponse, Fault> {
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        if !open.here.is_empty() {
            return Err(BusinessError::ObligationsOpen.into());
        }
        if !open.elsewhere.is_empty() {
            // Nothing begins: the answer names what is open and leaves the state as it is.
            let answer = RequestClosureResponse {
                state: BusinessAccountState::Active,
                obligations: open.elsewhere.clone(),
            };
            once.keep(tx, &answer).await?;
            return Ok(answer);
        }
        let person = who.person.to_string();
        let row = tx
            .optional::<StartClosure>((&open.account, &person))
            .await?;
        match row.as_ref().map(|row| row.0.as_str()) {
            Some("OK") => {}
            Some("OPEN") => return Err(BusinessError::ObligationsOpen.into()),
            Some("FORBIDDEN") => return Err(BusinessError::RightMissing.into()),
            Some("STATE") => return Err(Fault::changed()),
            _ => return Err(Fault::Damaged("outcome")),
        }
        let answer = RequestClosureResponse {
            state: BusinessAccountState::Closing,
            obligations: Vec::new(),
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn obligations_of(
        &self,
        ctx: &mut Context,
        request: ListObligationsRequest,
    ) -> Result<ListObligationsResponse, Fault> {
        let Some(open) = self.open_of(ctx, request.party_id).await? else {
            return ListObligationsResponse::accept(json!({}))
                .map_err(|_| Fault::Damaged("obligations"));
        };
        let here = open
            .here
            .iter()
            .map(|action| (open.account.clone(), action.as_str()));
        let other = open
            .elsewhere
            .iter()
            .map(|item| (item.as_str().to_owned(), "business.RequestClosure"));
        let items: Vec<Value> = here
            .chain(other)
            .map(|(reference, action)| {
                json!({ "kind": "OBLIGATION_KIND_OTHER", "reference": reference,
                    "action": action })
            })
            .collect();
        ListObligationsResponse::accept(json!({ "obligations": items }))
            .map_err(|_| Fault::Damaged("obligations"))
    }

    /// The end of a company that is closing and has nothing open.
    pub(crate) async fn close_company(
        &self,
        ctx: &mut Context,
        request: CloseRequest,
    ) -> Result<CloseResponse, Fault> {
        let done = CloseResponse::accept(json!({})).map_err(|_| Fault::Damaged("answer"))?;
        // Closing again, or an organisation without a company, changes nothing.
        let Some(open) = self.open_of(ctx, request.party_id).await? else {
            return Ok(done);
        };
        if !open.here.is_empty() || !open.elsewhere.is_empty() {
            return Err(BusinessError::ObligationsOpen.into());
        }
        self.boundaries.step_boundary(Boundary::new(
            "business.Close",
            "close_account",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.Close"), |tx| {
            let account = &open.account;
            Box::pin(async move {
                // The closing removes every user.
                let party_ids = whom(tx, account, About::Company).await?;
                let row = tx.optional::<CloseAccount>((account,)).await?;
                match row.as_ref().map(|row| row.0.as_str()) {
                    Some("ALREADY") => Ok(()),
                    Some("OK") => {
                        let event = BusinessAccountClosed {
                            party_ids,
                            company_id: account_id(account)?,
                        };
                        tell(tx, account, BusinessEvent::AccountClosed(event)).await
                    }
                    Some("OPEN") => Err(Fault::from(BusinessError::ObligationsOpen)),
                    Some("STATE") => Err(Fault::changed()),
                    _ => Err(Fault::Damaged("outcome")),
                }
            })
        })
        .await?;
        Ok(done)
    }

    /// `onboarding.completed` for a change of owner (BUS-121): the owners are those that
    /// `onboarding` confirms for the application, never those of the message.
    ///
    /// # Errors
    /// No answer of `onboarding`, one that does not fit, or no company of the organisation.
    pub async fn company_owners_changed(
        &self,
        ctx: &mut Context,
        application: &str,
        organisation: PartyId,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "business.ownersChanged",
            "read_application",
            Moment::BeforeSending,
        ));
        let found = self.others.application(application).await?;
        let mut owners: Vec<String> = found.owners.iter().map(PartyId::to_string).collect();
        owners.sort_unstable();
        owners.dedup();
        if found.organisation != organisation || owners.is_empty() {
            return Err(Fault::unavailable());
        }
        let account = self.facts_of(ctx, organisation).await?;
        let account = account.ok_or(Fault::not_found())?;
        let account = said(&account, "account").to_owned();
        let rights = crate::work::everything().to_string();
        self.boundaries.step_boundary(Boundary::new(
            "business.ownersChanged",
            "change_owners",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.ownersChanged"), |tx| {
            let (account, owners, rights) = (&account, &owners, &rights);
            Box::pin(async move {
                let owners: Vec<&str> = owners.iter().map(String::as_str).collect();
                let row = tx
                    .optional::<ChangeOwners>((account, &owners, rights))
                    .await?;
                match row.as_ref().map(|row| row.0.as_str()) {
                    Some("OK") => Ok::<_, Fault>(()),
                    _ => Err(Fault::changed()),
                }
            })
        })
        .await?;
        self.relate_owners(ctx, &account, organisation).await
    }
}

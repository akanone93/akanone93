// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Changes that need a second administrator, or the owner and a wait (BUS-015 for users).

use kit_contract::{Admitted, Approval, Halt, Hash, UuidText};
use kit_db::{Cause, Context, Tx};
use kit_flow::Boundary;
use kit_flow::Moment;
use kit_ids::{Instant, PartyId};
use serde_json::{Value, json};

use crate::access::{Acting, Touches, names_of};
use crate::module::{About, whom};
use crate::module::{accept, account_id, acting, one_row, read_answer, said, tell};
use crate::once::Once;
use crate::queries::{DecideTheChange, ListChangeRows, Propose, Withdraw};
use crate::users::tell_removed;
use crate::{
    BusinessChangeApplied, BusinessChangeKind, BusinessChangeRequested, BusinessChangeState,
    BusinessDecision, BusinessError, BusinessEvent, BusinessModule, BusinessUserInvited,
    DecideChangeRequest, DecideChangeResponse, Fault, ListChangesRequest, ListChangesResponse,
    WithdrawChangeRequest, WithdrawChangeResponse, op,
};

/// A change that now waits.
pub(crate) struct Asked {
    pub(crate) id: UuidText,
    pub(crate) hash: Hash,
    pub(crate) effective_at: Option<Instant>,
}

/// Why a change cannot be asked for or carried out.
fn refused(outcome: &str) -> Fault {
    match outcome {
        "FORBIDDEN" => BusinessError::RightMissing.into(),
        "NOT_FOUND" => Fault::not_found(),
        "STATE" => Fault::changed(),
        "LAST_ADMINISTRATOR" => BusinessError::LastAdministrator.into(),
        "CHANGE_WAITING" => BusinessError::ChangeWaiting.into(),
        "NOT_OPEN" => BusinessError::OrderNotOpen.into(),
        "CONTENT_CHANGED" => BusinessError::ContentChanged.into(),
        "OWN" => BusinessError::OwnOrder.into(),
        _ => Fault::Damaged("outcome"),
    }
}

fn kind_of(word: &str) -> Result<BusinessChangeKind, Fault> {
    let word = word.to_ascii_uppercase();
    accept(json!(format!("BUSINESS_CHANGE_KIND_{word}")))
}

fn time_of(value: &Value, key: &str) -> Result<Option<Instant>, Fault> {
    value
        .get(key)
        .filter(|v| !v.is_null())
        .cloned()
        .map(accept)
        .transpose()
}

/// Tells what a change that was carried out has done.
pub(crate) async fn tell_applied(tx: &mut Tx<'_>, told: &Value) -> Result<(), Fault> {
    let account = said(told, "account");
    let company_id = account_id(account)?;
    let kind = kind_of(said(told, "kind"))?;
    let party = || PartyId::parse(said(told, "item")).map_err(|_| Fault::Damaged("item"));
    match kind {
        BusinessChangeKind::UserAdd => {
            let party = party()?;
            let event = BusinessUserInvited {
                company_id,
                party_id: party,
            };
            tell(tx, account, BusinessEvent::UserInvited(event)).await?;
        }
        BusinessChangeKind::UserRemove => tell_removed(tx, account, party()?, "removed").await?,
        _ => {}
    }
    let effective = match time_of(told, "effective_at")? {
        Some(at) => at,
        None => time_of(told, "now")?.ok_or(Fault::Damaged("time"))?,
    };
    let event = BusinessChangeApplied {
        party_ids: whom(tx, account, About::Company).await?,
        company_id,
        change_id: accept(json!(said(told, "change")))?,
        kind,
        effective_at: effective,
    };
    tell(tx, account, BusinessEvent::ChangeApplied(event)).await
}

impl BusinessModule {
    pub(crate) async fn ask_change(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        account: &str,
        kind: &'static str,
        item: impl core::fmt::Display + Send,
        payload: &Value,
    ) -> Result<Asked, Fault> {
        let (id, payload) = (self.new_uuid(), payload.to_string());
        let (item, proposer) = (item.to_string(), who.person.to_string());
        let delay = crate::account::seconds(self.settings.owner_change_delay)?;
        let params = (&*id, account, kind, &*item, &*payload, &*proposer, delay);
        let row = tx.optional::<Propose>(params).await?;
        let text = row.ok_or(Fault::Damaged("answer"))?.0;
        let told: Value = serde_json::from_str(&text).map_err(|_| Fault::Damaged("answer"))?;
        if said(&told, "outcome") != "OK" {
            return Err(refused(said(&told, "outcome")));
        }
        let asked = Asked {
            id: accept(json!(id))?,
            hash: accept(json!(said(&told, "hash")))?,
            effective_at: time_of(&told, "effective_at")?,
        };
        let event = BusinessChangeRequested {
            party_ids: whom(tx, account, About::Company).await?,
            company_id: account_id(account)?,
            change_id: asked.id.clone(),
            kind: kind_of(kind)?,
            effective_at: asked.effective_at,
        };
        tell(tx, account, BusinessEvent::ChangeRequested(event)).await?;
        Ok(asked)
    }

    pub(crate) async fn do_list_changes(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListChanges>,
        request: ListChangesRequest,
    ) -> Result<ListChangesResponse, Fault> {
        let names = names_of::<op::ListChanges>();
        let member = self.require(ctx, acting(admitted)?, &names).await?;
        let after = request.page_token.map(|token| token.as_str().to_owned());
        let rows = ctx
            .read_boxed(|rx| {
                let params = (&*member.account, after.as_deref());
                Box::pin(async move { rx.all::<ListChangeRows>(params).await })
            })
            .await?;
        read_answer(&one_row(rows).ok_or(Fault::Damaged("answer"))?)
    }

    pub(crate) async fn do_withdraw_change(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::WithdrawChange>,
        request: WithdrawChangeRequest,
    ) -> Result<WithdrawChangeResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::WithdrawChange>();
        let member = self.require_in(tx, who, &names, Touches::default()).await?;
        let (id, person) = (request.change_id.to_string(), who.person.to_string());
        let params = (&*member.account, &*id, &*person);
        let row = tx.optional::<Withdraw>(params).await?;
        match row.as_ref().map(|row| row.0.as_str()) {
            Some("OK") => {}
            Some(other) => return Err(refused(other)),
            None => return Err(Fault::Damaged("answer")),
        }
        let answer = WithdrawChangeResponse {
            state: BusinessChangeState::Withdrawn,
        };
        once.keep(tx, &answer).await?;
        crate::ended::tell_withdrawn(tx).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.WithdrawChange",
            "withdraw_change",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    pub(crate) async fn do_decide_change(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecideChange>,
        request: DecideChangeRequest,
    ) -> Result<DecideChangeResponse, Halt<BusinessError>> {
        let record = admitted.principal().acting_for();
        let record = record.map_or_else(String::new, |w| w.whom().to_string());
        self.decide(ctx, admitted, request)
            .await
            .map_err(|fault| crate::fault::halt(fault, &record))
    }

    async fn decide(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecideChange>,
        request: DecideChangeRequest,
    ) -> Result<DecideChangeResponse, Fault> {
        let who = acting(admitted)?;
        let approve = request.decision == BusinessDecision::Approve;
        if approve {
            admitted
                .demand(&[Approval::ApprovePlus])
                .map_err(Fault::General)?;
        }
        let once = Once::of(admitted, &request)?;
        if approve {
            self.register_decided(ctx, admitted, who, &once, &request)
                .await?;
        }
        self.boundaries.step_boundary(Boundary::new(
            "business.DecideChange",
            "record_decision",
            Moment::BeforeChange,
        ));
        let answer = ctx
            .transaction_boxed(Cause::operation("business.DecideChange"), |tx| {
                let (once, request) = (&once, &request);
                Box::pin(async move { self.decide_in(tx, who, once, request, approve).await })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.DecideChange",
            "apply",
            Moment::AfterChange,
        ));
        Ok(answer)
    }

    async fn decide_in(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        once: &Once,
        request: &DecideChangeRequest,
        approve: bool,
    ) -> Result<DecideChangeResponse, Fault> {
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::DecideChange>();
        let member = self.require_in(tx, who, &names, Touches::default()).await?;
        let (id, person) = (request.change_id.to_string(), who.person.to_string());
        let hash = request.content_hash.to_string();
        let params = (&*member.account, &*id, &*person, approve, &*hash);
        let row = tx.optional::<DecideTheChange>(params).await?;
        let text = row.ok_or(Fault::Damaged("answer"))?.0;
        let told: Value = serde_json::from_str(&text).map_err(|_| Fault::Damaged("answer"))?;
        let state = match said(&told, "outcome") {
            "APPLIED" => BusinessChangeState::Applied,
            "REFUSED" => BusinessChangeState::Refused,
            other => return Err(refused(other)),
        };
        let effective_at = if state == BusinessChangeState::Applied {
            tell_applied(tx, &told).await?;
            time_of(&told, "now")?
        } else {
            None
        };
        let answer = DecideChangeResponse {
            state,
            effective_at,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }
}

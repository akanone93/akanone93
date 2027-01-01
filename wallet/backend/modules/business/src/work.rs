// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What happens without a request: the events of other modules and the work of the worker.

use kit_db::{Cause, Context};
use kit_flow::Moment;
use kit_flow::{Boundary, Round};
use kit_ids::{CompanyAccountId, PartyId, RelationId};
use serde_json::{Value, json};
use std::collections::BTreeSet;

use crate::changes::tell_applied;
use crate::module::{accept, said};
use crate::queries::{
    AddWallet, ApplyDue, ClearOld, CreateAccount, DueChanges, ExpireInvitations, OpenTasks,
    PartyChanged, RelationEnded, SetRelations, TaskDone, Unrelated, Unwalleted,
};
use crate::rights::PAIRS;
use crate::users::{codes_for, tell_removed, word};
use crate::{Application, BusinessModule, BusinessRight, Fault, Unavailable};

/// Every right of §10.2 on every account, which the owners of a new company hold.
pub(crate) fn everything() -> Value {
    let upper = str::to_ascii_uppercase;
    let rights = PAIRS.iter().map(|(service, actions)| {
        let actions: Vec<String> = actions
            .iter()
            .map(|a| format!("BUSINESS_ACTION_{}", upper(a)))
            .collect();
        json!({
            "service": format!("BUSINESS_RIGHT_SERVICE_{}", upper(service)),
            "actions": actions,
            "allAccounts": true,
        })
    });
    rights.collect()
}

fn owners_of(application: &Application) -> Vec<String> {
    let owners: BTreeSet<String> = application.owners.iter().map(PartyId::to_string).collect();
    owners.into_iter().collect()
}

impl BusinessModule {
    /// `onboarding.completed` of the kind `business` (BUS-001): one account, one first wallet,
    /// the owners as administrators, however often it is delivered.
    ///
    /// # Errors
    /// Another module gave no answer or one that does not fit; the delivery is made again.
    pub async fn company_onboarded(
        &self,
        ctx: &mut Context,
        application: &str,
        organisation: PartyId,
    ) -> Result<(), Fault> {
        let flow = "business.onboarded";
        self.boundaries.step_boundary(Boundary::new(
            flow,
            "read_application",
            Moment::BeforeSending,
        ));
        let found = self.others.application(application).await?;
        let owners = owners_of(&found);
        if found.organisation != organisation || owners.is_empty() {
            return Err(Fault::unavailable());
        }
        let account = self.open_account(ctx, application, &found, &owners).await?;
        self.open_first_wallet(ctx, &account, organisation, application)
            .await?;
        self.relate_owners(ctx, &account, organisation).await
    }

    async fn open_account(
        &self,
        ctx: &mut Context,
        application: &str,
        found: &Application,
        owners: &[String],
    ) -> Result<String, Fault> {
        let id = CompanyAccountId::new(&*self.clock, &*self.random).to_string();
        let organisation = found.organisation.to_string();
        let rights = everything().to_string();
        self.boundaries.step_boundary(Boundary::new(
            "business.onboarded",
            "create_account",
            Moment::BeforeChange,
        ));
        let row = ctx
            .transaction_boxed(Cause::operation("business.onboarded"), |tx| {
                let (id, organisation, rights) = (&id, &organisation, &rights);
                Box::pin(async move {
                    let owners: Vec<&str> = owners.iter().map(String::as_str).collect();
                    let region = found.region.as_deref();
                    let params = (
                        &**id,
                        &**organisation,
                        application,
                        region,
                        &*owners,
                        &**rights,
                    );
                    Ok::<_, Fault>(tx.optional::<CreateAccount>(params).await?)
                })
            })
            .await?;
        // Nothing where the organisation has an account of another application.
        row.and_then(|row| row.0).ok_or(Fault::changed())
    }

    async fn open_first_wallet(
        &self,
        ctx: &mut Context,
        account: &str,
        organisation: PartyId,
        application: &str,
    ) -> Result<(), Fault> {
        let row = ctx
            .read_boxed(|rx| Box::pin(async move { rx.optional::<Unwalleted>((account,)).await }))
            .await?;
        if !row.ok_or(Fault::Damaged("account"))?.0 {
            return Ok(());
        }
        self.boundaries.step_boundary(Boundary::new(
            "business.onboarded",
            "open_wallet",
            Moment::BeforeSending,
        ));
        let wallet = self.others.open_wallet(organisation, application).await?;
        let wallet = wallet.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "business.onboarded",
            "add_wallet",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.onboarded"), |tx| {
            let wallet = &wallet;
            Box::pin(async move {
                tx.optional::<AddWallet>((account, wallet)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    pub(crate) async fn relate_owners(
        &self,
        ctx: &mut Context,
        account: &str,
        organisation: PartyId,
    ) -> Result<(), Fault> {
        let rows = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<Unrelated>((account,)).await }))
            .await?;
        let rights: Vec<BusinessRight> = match everything() {
            Value::Array(all) => all.into_iter().map(accept).collect::<Result<_, _>>()?,
            _ => return Err(Fault::Damaged("rights")),
        };
        let codes = codes_for(&rights, true);
        let (mut parties, mut relations) = (Vec::new(), Vec::new());
        for (party,) in rows {
            let person = PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?;
            self.boundaries.step_boundary(Boundary::new(
                "business.onboarded",
                "add_relation",
                Moment::BeforeSending,
            ));
            let relation = self
                .others
                .add_relation(person, organisation, &codes)
                .await?;
            relations.push(relation.to_string());
            parties.push(party);
        }
        if parties.is_empty() {
            return Ok(());
        }
        self.boundaries.step_boundary(Boundary::new(
            "business.onboarded",
            "set_relations",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.onboarded"), |tx| {
            let (parties, relations) = (&parties, &relations);
            Box::pin(async move {
                let parties: Vec<&str> = parties.iter().map(String::as_str).collect();
                let relations: Vec<&str> = relations.iter().map(String::as_str).collect();
                let params = (account, &*parties, &*relations);
                tx.optional::<SetRelations>(params).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// `parties` says that the organisation is restricted or deceased, or no longer (§3.1).
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn party_restricted(
        &self,
        ctx: &mut Context,
        organisation: PartyId,
        restricted: bool,
    ) -> Result<(), Fault> {
        let organisation = organisation.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "business.partyChanged",
            "set_state",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.partyChanged"), |tx| {
            let organisation = &organisation;
            Box::pin(async move {
                tx.optional::<PartyChanged>((organisation, restricted))
                    .await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// A relation `business_user_of` has ended: the access ends with it (§3.2).
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn relation_ended(
        &self,
        ctx: &mut Context,
        relation: RelationId,
    ) -> Result<(), Fault> {
        let relation = relation.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "business.relationEnded",
            "remove_user",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.relationEnded"), |tx| {
            let relation = &relation;
            Box::pin(async move {
                let row = tx.optional::<RelationEnded>((relation,)).await?;
                let Some(text) = row.and_then(|row| row.0) else {
                    return Ok(());
                };
                let told: Value =
                    serde_json::from_str(&text).map_err(|_| Fault::Damaged("answer"))?;
                let party = PartyId::parse(said(&told, "party"));
                let party = party.map_err(|_| Fault::Damaged("party"))?;
                tell_removed(tx, said(&told, "account"), party, "relation_ended").await
            })
        })
        .await
    }

    /// One round of the worker: invitations that have ended, changes of a single owner whose
    /// wait is over, what can no longer be repeated, and the relations and sessions that still
    /// have to end.
    ///
    /// # Errors
    /// The database did not do the work. A module that gives no answer leaves its task for the
    /// next round.
    pub async fn run_due(&self, ctx: &mut Context) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "business.work",
            "expire_invitations",
            Moment::BeforeChange,
        ));
        let mut round = Round::new();
        let expired = ctx.transaction_boxed(Cause::operation("business.work"), |tx| {
            Box::pin(async move {
                tx.optional::<ExpireInvitations>(()).await?;
                Ok::<_, Fault>(())
            })
        });
        round.note(expired.await);
        round.note(self.clear_old(ctx).await);
        round.note(self.apply_due(ctx).await);
        round.note(self.run_reviews(ctx).await);
        round.note(self.run_withdrawn(ctx).await);
        round.note(self.end_outside(ctx).await);
        round.end()
    }

    /// Calls of software past every skew and uploads that are done with; an upload that
    /// nobody finished waits as long as something waits for a person.
    async fn clear_old(&self, ctx: &mut Context) -> Result<(), Fault> {
        let keep = crate::account::seconds(self.settings.approval_lifetime)?;
        self.boundaries.step_boundary(Boundary::new(
            "business.work",
            "clear_old",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.work"), |tx| {
            Box::pin(async move {
                tx.optional::<ClearOld>((keep,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn apply_due(&self, ctx: &mut Context) -> Result<(), Fault> {
        let due = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<DueChanges>(()).await }))
            .await?;
        for (change,) in due {
            // The guard learns of the change before it takes effect (BUS-018).
            if !self.register_change(ctx, &change).await? {
                continue;
            }
            self.boundaries.step_boundary(Boundary::new(
                "business.work",
                "apply_change",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("business.work"), |tx| {
                let change = &change;
                Box::pin(async move {
                    let row = tx.optional::<ApplyDue>((change,)).await?;
                    let text = row.ok_or(Fault::Damaged("answer"))?.0;
                    let told: Value =
                        serde_json::from_str(&text).map_err(|_| Fault::Damaged("answer"))?;
                    if word(&told) == "APPLIED" {
                        tell_applied(tx, &told).await?;
                    }
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }

    async fn end_outside(&self, ctx: &mut Context) -> Result<(), Fault> {
        let tasks = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<OpenTasks>(()).await }))
            .await?;
        for (task, kind, party, organisation, relation, rights, administer) in tasks {
            let person = PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?;
            let organisation =
                PartyId::parse(&organisation).map_err(|_| Fault::Damaged("party"))?;
            let relation = relation.map(|r| RelationId::parse(&r));
            let relation = relation
                .transpose()
                .map_err(|_| Fault::Damaged("relation"))?;
            self.boundaries.step_boundary(Boundary::new(
                "business.work",
                "call_outside",
                Moment::BeforeSending,
            ));
            let done: Result<(), Unavailable> = match (kind.as_str(), relation) {
                ("end_sessions", _) => self.others.end_sessions(person, organisation).await,
                ("end_relation", Some(relation)) => self.others.end_relation(relation).await,
                ("sync_relation", Some(relation)) => {
                    let rights: Vec<Value> =
                        serde_json::from_str(rights.as_deref().unwrap_or("[]"))
                            .map_err(|_| Fault::Damaged("rights"))?;
                    let rights: Vec<BusinessRight> =
                        rights.into_iter().map(accept).collect::<Result<_, _>>()?;
                    let codes = codes_for(&rights, administer.unwrap_or(false));
                    self.others.sync_relation(relation, &codes).await
                }
                _ => return Err(Fault::Damaged("task")),
            };
            if done.is_err() {
                continue;
            }
            self.boundaries.step_boundary(Boundary::new(
                "business.work",
                "task_done",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("business.work"), |tx| {
                let task = &task;
                Box::pin(async move {
                    tx.optional::<TaskDone>((task,)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }
}

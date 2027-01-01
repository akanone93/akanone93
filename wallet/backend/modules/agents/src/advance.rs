// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What goes on by itself: the deposit, the float wallets, activation, restrictions and
//! deadlines (AGT-005, AGT-008, AGT-009, AGT-026, AGT-113). Each may run again.

use kit_db::{At, Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::{DeviceId, PartyId, WalletId};

use crate::application::class_of;
use crate::core::{Agent, changed_state, code, read_id, tell};
use crate::fault::{DAMAGED, Fault};
use crate::queries::{
    CanGoOn, DepositOf, LockAgent, Narrowed, OpenReady, OutletsOf, ResumeDue, SetDepositWallet,
    SetFloatWallet, SetRestricted, SetState, SignersOf, TrainingDone, Unactivated,
    UnbindEverywhere, Unrestricted,
};
use crate::{AgentEvent, AgentModule, AgentRegistered, Answer, Outside, Purpose, Unanswered};

/// Outlet, state, float wallet and whether a device is bound.
pub(crate) type OutletRow = (String, String, Option<String>, bool);

impl<O: Outside> AgentModule<O> {
    /// Takes the agent as far as it can go. Two runs at once give one activation.
    ///
    /// # Errors
    /// Where an answer does not come; nothing is taken as done, and the run is repeated.
    pub async fn advance(&self, ctx: &mut Context, party: PartyId) -> Answer<()> {
        self.go_on(ctx, party).await.map_err(|_| Unanswered)
    }

    async fn go_on(&self, ctx: &mut Context, party: PartyId) -> Result<(), Fault> {
        let Some(agent) = self.agent(ctx, party).await? else {
            return Ok(());
        };
        if agent.state == "approved" {
            self.deposit(ctx, &agent).await?;
        }
        for (outlet, _, wallet, device) in self.outlets(ctx, agent.row).await? {
            let ready = matches!(agent.state.as_str(), "training" | "active" | "approved");
            if ready && device && wallet.is_none() {
                self.boundaries.step_boundary(Boundary::new(
                    "agent.Advance",
                    "float",
                    Moment::BeforeSending,
                ));
                let signers = self.signers(ctx, agent.row).await?;
                let wallet = self
                    .outside
                    .open_wallet(&outlet, Purpose::Float, &signers)
                    .await?
                    .to_string();
                self.boundaries.step_boundary(Boundary::new(
                    "agent.Advance",
                    "float",
                    Moment::BeforeChange,
                ));
                ctx.transaction_boxed(Cause::operation("agent.Advance"), |tx| {
                    let (outlet, wallet) = (&outlet, &wallet);
                    Box::pin(async move {
                        Ok::<_, Fault>(tx.run::<SetFloatWallet>((outlet, wallet)).await?)
                    })
                })
                .await?;
            }
        }
        self.activate(ctx, &agent).await
    }

    /// The two of the staff who approved the contract.
    async fn signers(&self, ctx: &mut Context, row: i64) -> Result<Vec<String>, Fault> {
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<SignersOf>((row,)).await?) })
            })
            .await?;
        found.map(|(signers,)| signers).ok_or(DAMAGED)
    }

    /// The deposit wallet is restricted against debit and watched until it holds the amount.
    async fn deposit(&self, ctx: &mut Context, agent: &Agent) -> Result<(), Fault> {
        let row = agent.row;
        let (wallet, required, _) = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<DepositOf>((row,)).await?) })
            })
            .await?
            .ok_or(DAMAGED)?;
        let Some(required) = required else {
            return Ok(());
        };
        let party = agent.party.to_string();
        let wallet: WalletId = if let Some(wallet) = wallet {
            read_id(&wallet)?
        } else {
            self.boundaries.step_boundary(Boundary::new(
                "agent.Advance",
                "deposit",
                Moment::BeforeSending,
            ));
            let signers = self.signers(ctx, row).await?;
            self.outside
                .open_wallet(&party, Purpose::Deposit, &signers)
                .await?
        };
        self.boundaries.step_boundary(Boundary::new(
            "agent.Advance",
            "deposit",
            Moment::BeforeSending,
        ));
        self.outside
            .restrict(wallet, Purpose::Deposit, true)
            .await?;
        let balance = self.outside.balance(wallet).await?;
        let arrived = !balance.stale && balance.available_minor >= required;
        let wallet = wallet.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "agent.Advance",
            "deposit",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("agent.Advance"), |tx| {
            let (wallet, party) = (&wallet, &party);
            Box::pin(async move {
                tx.run::<SetDepositWallet>((row, wallet)).await?;
                if arrived
                    && tx
                        .optional::<SetState>((row, "approved", "training", None))
                        .await?
                        .is_some()
                {
                    changed_state(tx, party, "approved", "training", "deposit_arrived").await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Active with a passed test and one outlet with device and float (AGT-008); then every
    /// outlet that is ready opens.
    async fn activate(&self, ctx: &mut Context, agent: &Agent) -> Result<(), Fault> {
        let row = agent.row;
        let party = agent.party;
        let class = code(&agent.class)?;
        self.boundaries.step_boundary(Boundary::new(
            "agent.Advance",
            "activate",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("agent.Advance"), |tx| {
            let class = &class;
            Box::pin(async move {
                let state = tx.optional::<LockAgent>((row,)).await?;
                let state = state.ok_or(DAMAGED)?.0;
                let text = party.to_string();
                let trained = tx.optional::<TrainingDone>((&text,)).await?;
                let trained = trained.is_some_and(|(passed, _)| passed.is_some());
                let outlets = tx.all::<OutletsOf>((row,)).await?;
                let equipped = outlets
                    .iter()
                    .any(|(_, _, wallet, device)| wallet.is_some() && *device);
                if state == "training" && trained && equipped {
                    tx.optional::<SetState>((row, "training", "active", None))
                        .await?;
                    changed_state(tx, &text, "training", "active", "activated").await?;
                    let outlet_ids = outlets
                        .iter()
                        .map(|o| read_id(&o.0))
                        .collect::<Result<_, _>>()?;
                    let registered = AgentRegistered {
                        agent_id: party,
                        class_code: class.clone(),
                        outlet_ids,
                    };
                    tell(tx, &text, AgentEvent::Registered(registered)).await?;
                }
                for (outlet,) in tx.all::<OpenReady>((row,)).await? {
                    changed_state(tx, &outlet, "setup", "open", "ready").await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    pub(crate) async fn outlets(
        &self,
        ctx: &mut Context,
        row: i64,
    ) -> Result<Vec<OutletRow>, Fault> {
        ctx.read_boxed(|tx| {
            Box::pin(async move { Ok::<_, Fault>(tx.all::<OutletsOf>((row,)).await?) })
        })
        .await
    }

    /// `identity.deviceRemoved`: the device serves nowhere from now on (AGT-026).
    ///
    /// # Errors
    /// Where the database does not answer.
    pub async fn device_removed(&self, ctx: &mut Context, device: DeviceId) -> Answer<()> {
        let device = device.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "agent.DeviceRemoved",
            "store",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("agent.DeviceRemoved"), |tx| {
            let device = &device;
            Box::pin(async move {
                Ok::<_, Fault>(tx.all::<UnbindEverywhere>((device,)).await.map(|_| ())?)
            })
        })
        .await
        .map_err(|_| Unanswered)
    }

    /// Ends pauses and closures whose time is over, stops records that were not activated in
    /// time, and brings the restriction of each float to what its outlet asks for.
    ///
    /// # Errors
    /// Where an answer does not come; what was not done is done by the next run.
    pub async fn tend(&self, ctx: &mut Context, page: u32) -> Answer<()> {
        self.tend_once(ctx, i64::from(page))
            .await
            .map_err(|_| Unanswered)
    }

    async fn tend_once(&self, ctx: &mut Context, page: i64) -> Result<(), Fault> {
        let values = self.values().await?;
        // Before the deadlines: a record that begins to end in this run is finished by a later
        // one, so that its state is seen.
        let ending = self.terminations(ctx, &values, page).await;
        let deadline = values.activation_deadline_seconds;
        self.boundaries.step_boundary(Boundary::new(
            "agent.Tend",
            "deadlines",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("agent.Tend"), |tx| {
            Box::pin(async move {
                for (outlet, old) in tx.all::<ResumeDue>((page,)).await? {
                    changed_state(tx, &outlet, &old, "open", "time_over").await?;
                }
                for (party,) in tx.all::<Unactivated>((deadline, page)).await? {
                    changed_state(tx, &party, "approved", "terminating", "not_activated").await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await?;
        // Every part runs; a part without an answer does not hold back the next.
        [
            self.restrictions(ctx, page).await,
            self.go_on_all(ctx, page).await,
            self.credit_registrations(ctx, &values, page).await,
            self.public_figures(ctx, &values, page).await,
            self.supervise(ctx, &values).await,
            ending,
            self.remind_training(ctx, &values, page).await,
            self.tell_narrowings(ctx, &values, page).await,
            self.errands(ctx, &values, page).await,
        ]
        .into_iter()
        .collect()
    }

    /// Takes up what a stopped run or an answer from outside has left (AGT-005, AGT-008). One
    /// record without an answer does not hold back the others.
    async fn go_on_all(&self, ctx: &mut Context, page: i64) -> Result<(), Fault> {
        let (mut after, mut failed) = (0, None);
        loop {
            let found = ctx
                .read_boxed(|tx| {
                    Box::pin(async move { Ok::<_, Fault>(tx.all::<CanGoOn>((after, page)).await?) })
                })
                .await?;
            let Some((last, _)) = found.last() else {
                return failed.map_or(Ok(()), Err);
            };
            after = *last;
            for (_, party) in &found {
                if let Err(fault) = self.go_on(ctx, read_id(party)?).await {
                    failed = Some(fault);
                }
            }
        }
    }

    /// A float of a suspended outlet is restricted on both sides; a lifted one is free.
    pub(crate) async fn restrictions(&self, ctx: &mut Context, page: i64) -> Result<(), Fault> {
        let open = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.all::<Unrestricted>((page,)).await?) })
            })
            .await?;
        for (outlet, wallet, on) in open {
            self.boundaries.step_boundary(Boundary::new(
                "agent.Tend",
                "restrict",
                Moment::BeforeSending,
            ));
            let wallet = read_id(&wallet)?;
            self.outside.restrict(wallet, Purpose::Float, on).await?;
            self.boundaries.step_boundary(Boundary::new(
                "agent.Tend",
                "restrict",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("agent.Tend"), |tx| {
                let outlet = &outlet;
                Box::pin(async move {
                    Ok::<_, Fault>(tx.run::<SetRestricted>((outlet, on)).await.map(|_| ())?)
                })
            })
            .await?;
        }
        Ok(())
    }

    /// The services of the class, without what a change has taken away: from its date, and
    /// never before the agent had `agent.classNotice` to see it (AGT-013).
    pub(crate) async fn class_services(
        &self,
        ctx: &mut Context,
        values: &crate::Values,
        row: i64,
        class: &str,
        services: &[crate::Kind],
    ) -> Result<(), Fault> {
        let class = class_of(values, class)?;
        let notice = values.class_notice_seconds;
        let narrowed = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.all::<Narrowed>((row, notice)).await?) })
            })
            .await?;
        let ended = |service: &crate::Kind| {
            values.narrowings.iter().any(|n| {
                n.class_code == class.code
                    && n.services.contains(service)
                    && narrowed
                        .iter()
                        .any(|(code, At(from))| *code == n.class_code && *from == n.from)
            })
        };
        if services
            .iter()
            .all(|s| class.services.contains(s) && !ended(s))
        {
            Ok(())
        } else {
            Err(crate::AgentError::ServiceNotInClass.into())
        }
    }
}

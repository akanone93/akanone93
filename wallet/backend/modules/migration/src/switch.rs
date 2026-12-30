// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Sign-in and parallel use (MIG-060..068): which system leads for a customer. The old
//! system is stopped before the new one accepts, and the new one stops before the old one
//! is let go on, so there is never a moment with two.

use kit_contract::{Admitted, Caller, Code};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;
use kit_money::{Instant, Money};

use crate::fault::{DAMAGED, Fault};
use crate::module::MigrationModule;
use crate::once::Once;
use crate::ports::{PortError, Standing};
use crate::queries::{
    AddNotice, AddSwitch, BeginSwitch, CloseOld, CommitReturn, CommitSwitch, Eligible, FailSwitch,
    LockSwitch, MaySwitch, NoticeAt, OpenSwitches, PlaceMembers, SetReturning, SetTold, ViewSwitch,
};
use crate::{
    GoBackRequest, GoBackResponse, MigrationCustomerReturned, MigrationCustomerSwitched,
    MigrationError, MigrationEvent, StartSwitchRequest, StartSwitchResponse, op,
};

const DAY: i64 = 86_400_000;
/// A switch or a way back that is older was given up by its request.
const STALE: i64 = 60_000;

/// Which system accepts payments of a customer (MIG-062).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leading {
    /// The old system.
    Old,
    /// The wallet system.
    New,
}

const FAILED: Fault = Fault::Own(MigrationError::SwitchFailed);
const NO_WAY_BACK: Fault = Fault::Own(MigrationError::WayBackNotPossible);
const OTHER_SYSTEM: Fault = Fault::Own(MigrationError::SystemNotLeading);

fn party_row(party: PartyId) -> RowId {
    RowId::new(party.to_bytes())
}

/// A customer asks only for the own party; staff for any. Asked after the key, so that a
/// key with another content is told as such.
fn own(caller: Caller, asker: Option<PartyId>, party: PartyId) -> Result<(), Fault> {
    if caller == Caller::Customer && asker != Some(party) {
        return Err(Fault::General(GeneralError::NotFound));
    }
    Ok(())
}

/// The same money in every currency; nothing and zero are the same.
fn same(left: &[Money], right: &[Money]) -> bool {
    let part = |all: &[Money]| {
        let mut all: Vec<(&str, i64)> = all
            .iter()
            .filter(|m| m.minor_units() != 0)
            .map(|m| (m.currency().code(), m.minor_units()))
            .collect();
        all.sort_unstable();
        all
    };
    part(left) == part(right)
}

fn state(word: &str) -> Result<Code, Fault> {
    Code::parse(word).map_err(|_| DAMAGED)
}

impl MigrationModule {
    fn now_ms(&self) -> i64 {
        self.clock.now().unix_millis()
    }

    /// Which system leads for this customer. One who never was in the old system is here.
    ///
    /// # Errors
    ///
    /// An error of the database.
    pub async fn leading(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<Leading, crate::Refusal<MigrationError>> {
        let party = party.to_string();
        let found: Result<Leading, Fault> = ctx
            .read_boxed(|rx| {
                let party = &party;
                Box::pin(async move {
                    if let Some(row) = rx.optional::<ViewSwitch>((party,)).await? {
                        let new = matches!(row.0.as_str(), "new_leading" | "closed_old") && !row.1;
                        return Ok(if new { Leading::New } else { Leading::Old });
                    }
                    let moved = rx.optional::<Eligible>((party,)).await? == Some((true,));
                    Ok(if moved { Leading::Old } else { Leading::New })
                })
            })
            .await;
        found.map_err(crate::fault::refusal)
    }

    pub(crate) async fn switch(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::StartSwitch>,
        request: StartSwitchRequest,
    ) -> Result<StartSwitchResponse, Fault> {
        let party = request.party_id;
        let principal = admitted.principal();
        let (caller, asker) = (principal.caller(), principal.party());
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        // MIG-061: a customer comes in only after the first sign-in.
        let proven = caller != Caller::Customer
            || asker == Some(party) && self.ports.new.first_sign_in(party).await == Ok(true);
        self.settle_switch(ctx, party).await?;
        // A repeat of one request joins the attempt that it began.
        let key = admitted.key().ok_or(Fault::invalid("key"))?.to_string();
        let mark = self
            .keys
            .mark("attempt", &[key.as_bytes(), &party.to_bytes()]);
        let attempt = RowId::new(*mark.first_chunk::<16>().ok_or(DAMAGED)?);
        if proven && own(caller, asker, party).is_ok() {
            self.seat(ctx, party).await?;
        }
        let started = self.now_ms();
        let text = party.to_string();
        let cause = || Cause::operation("migration.StartSwitch");
        let boundary = Boundary::new("migration.Switch", "store2", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let first = ctx
            .transaction_boxed(cause(), |tx| {
                let (once, text) = (once.clone(), &text);
                Box::pin(async move {
                    if let Some(first) = once.answer::<StartSwitchResponse>(tx).await? {
                        return Ok::<_, Fault>(Some(first));
                    }
                    own(caller, asker, party)?;
                    if !proven {
                        return Err(Fault::General(GeneralError::NotAllowed));
                    }
                    if tx.optional::<Eligible>((text,)).await? != Some((true,)) {
                        return Err(Fault::General(GeneralError::NotFound));
                    }
                    // MIG-070: not before the wave, whoever asks.
                    if tx.optional::<MaySwitch>((text,)).await? != Some((true,)) {
                        return Err(Fault::General(GeneralError::FeatureDisabled));
                    }
                    tx.run::<AddSwitch>((text, started, party_row(party)))
                        .await?;
                    let locked = tx.lock::<LockSwitch>(&[party_row(party)]).await?;
                    let row = locked.into_iter().next().ok_or(DAMAGED)?;
                    match row.0.as_str() {
                        "old_leading" if row.2 => {
                            tx.run::<BeginSwitch>((text, attempt, started)).await?;
                        }
                        "switching" if row.5 == attempt => {}
                        "new_leading" | "closed_old" => return Err(OTHER_SYSTEM),
                        _ => return Err(FAILED),
                    }
                    Ok(None)
                })
            })
            .await?;
        if let Some(first) = first {
            return Ok(first);
        }
        if self.prepare(party).await.is_ok() {
            let now = self.now_ms();
            let back = i64::from(self.settings.way_back_days().min(30)).saturating_mul(DAY);
            let until = now.saturating_add(back);
            let boundary = Boundary::new("migration.Switch", "store", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            let done = ctx
                .transaction_boxed(cause(), |tx| {
                    let (once, text) = (once.clone(), &text);
                    Box::pin(async move {
                        if let Some(first) = once.answer(tx).await? {
                            return Ok::<_, Fault>(Some(first));
                        }
                        let rows = tx.run::<CommitSwitch>((text, attempt, now, until)).await?;
                        if rows != 1 {
                            return Ok::<_, Fault>(None);
                        }
                        let event = MigrationCustomerSwitched {
                            party_id: party,
                            switched_at: Instant::from_unix_millis(now).map_err(|_| DAMAGED)?,
                        };
                        let event = MigrationEvent::CustomerSwitched(event);
                        kit_events::write(tx, party, &event).await?;
                        let state = state("new_leading")?;
                        once.keep(tx, StartSwitchResponse { state }).await.map(Some)
                    })
                })
                .await?;
            if let Some(answer) = done {
                self.settle_switch(ctx, party).await?;
                return Ok(answer);
            }
        }
        // The old system stays leading and the customer is told (MIG-063).
        self.give_up(ctx, &text, attempt).await?;
        self.settle_switch(ctx, party).await?;
        Err(FAILED)
    }

    /// Gives a customer of the old system its place in the waves, if it has none. It stands
    /// also when the switch is refused: a region that changes later moves nobody (MIG-071).
    async fn seat(&self, ctx: &mut Context, party: PartyId) -> Result<(), Fault> {
        let Ok(mut members) = self.ports.launch.members(&[party]).await else {
            return Ok(());
        };
        members.retain(|member| member.party == party);
        members.truncate(1);
        if members.is_empty() {
            return Ok(());
        }
        let (rows, text) = (self.places(&members), party.to_string());
        self.boundaries.step_boundary(Boundary::new(
            "migration.switch",
            "seat",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("migration.StartSwitch"), |tx| {
            let (rows, text) = (&rows, &text);
            Box::pin(async move {
                if tx.optional::<Eligible>((text,)).await? == Some((true,)) {
                    tx.run::<PlaceMembers>((rows,)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Stops the old system, compares the money and holds what is pending there (MIG-064).
    async fn prepare(&self, party: PartyId) -> Result<(), PortError> {
        let Standing { balances, pending } = self.ports.old.stop(party).await?;
        if !same(&balances, &self.ports.new.balances(party).await?) {
            return Err(PortError::Refused("balances_differ"));
        }
        self.ports.new.hold_pending(party, &pending).await
    }

    async fn give_up(&self, ctx: &mut Context, party: &str, attempt: RowId) -> Result<(), Fault> {
        let boundary = Boundary::new("migration.GiveUp", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("migration.StartSwitch"), |tx| {
            Box::pin(async move {
                tx.run::<FailSwitch>((party, attempt)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Tells both systems what the row says, until both have taken it.
    async fn settle_switch(&self, ctx: &mut Context, party: PartyId) -> Result<(), Fault> {
        let text = party.to_string();
        let row = ctx
            .read_boxed(|rx| {
                let text = &text;
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<ViewSwitch>((text,)).await?) })
            })
            .await?;
        let Some((word, going_back, told, ..)) = row else {
            return Ok(());
        };
        if told || going_back {
            return Ok(());
        }
        let (old, new) = (&self.ports.old, &self.ports.new);
        let done = match word.as_str() {
            "new_leading" => {
                let accepted = new.accept_payments(party, true).await;
                accepted.and(old.moved(party).await)
            }
            "old_leading" => {
                let stopped = new.accept_payments(party, false).await;
                let released = new.release_pending(party).await;
                // The old system goes on only when the new one has stopped.
                match stopped.and(released) {
                    Ok(()) => old.release(party).await,
                    failed => failed,
                }
            }
            _ => return Ok(()),
        };
        if done.is_err() {
            return Ok(());
        }
        let boundary = Boundary::new("migration.SettleSwitch", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("migration.Switch"), |tx| {
            let (text, word) = (&text, &word);
            Box::pin(async move {
                tx.run::<SetTold>((text, word)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    pub(crate) async fn back(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GoBack>,
        request: GoBackRequest,
    ) -> Result<GoBackResponse, Fault> {
        let party = request.party_id;
        let principal = admitted.principal();
        let (caller, asker) = (principal.caller(), principal.party());
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        let (text, now) = (party.to_string(), self.now_ms());
        let open = self.settings.way_back_days() > 0;
        let boundary = Boundary::new("migration.Back", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let first = ctx
            .transaction_boxed(Cause::operation("migration.GoBack"), |tx| {
                let (once, text) = (once.clone(), &text);
                Box::pin(async move {
                    if let Some(first) = once.answer::<GoBackResponse>(tx).await? {
                        return Ok::<_, Fault>(Some(first));
                    }
                    own(caller, asker, party)?;
                    let locked = tx.lock::<LockSwitch>(&[party_row(party)]).await?;
                    let row = locked.into_iter().next().ok_or(OTHER_SYSTEM)?;
                    let (word, going_back, told, _, until, _) = row;
                    match word.as_str() {
                        // A way back that is already on its way is joined.
                        "new_leading" if going_back => {}
                        "new_leading" if open && now <= until => {
                            tx.run::<SetReturning>((text, true, told)).await?;
                        }
                        "new_leading" | "closed_old" => return Err(NO_WAY_BACK),
                        _ => return Err(OTHER_SYSTEM),
                    }
                    Ok(None)
                })
            })
            .await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let answer = GoBackResponse {
            state: state("old_leading")?,
        };
        let keep = Some((once, answer.clone()));
        if !self.return_to_old(ctx, party, keep).await? {
            return Err(NO_WAY_BACK);
        }
        Ok(answer)
    }

    /// MIG-066, MIG-067: the new system stops, the old one confirms the movements, then it
    /// leads. Without the confirmation the new system stays leading.
    async fn return_to_old(
        &self,
        ctx: &mut Context,
        party: PartyId,
        keep: Option<(Once, GoBackResponse)>,
    ) -> Result<bool, Fault> {
        let text = party.to_string();
        let row = ctx
            .read_boxed(|rx| {
                let text = &text;
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<ViewSwitch>((text,)).await?) })
            })
            .await?;
        let since = row.ok_or(DAMAGED)?.3;
        let since = Instant::from_unix_millis(since).map_err(|_| DAMAGED)?;
        let delivered = async {
            self.ports.new.accept_payments(party, false).await?;
            let movements = self.ports.new.movements_since(party, since).await?;
            self.ports.old.deliver(party, &movements).await
        }
        .await;
        let now = self.clock.now();
        let done = delivered.is_ok();
        let boundary = Boundary::new("migration.ReturnToOld", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("migration.GoBack"), |tx| {
            let (text, keep) = (&text, keep.clone());
            Box::pin(async move {
                if let Some((once, answer)) = keep.filter(|_| done)
                    && once.answer::<GoBackResponse>(tx).await?.is_none()
                {
                    returned(tx, text, party, done, now).await?;
                    once.keep(tx, answer).await?;
                    return Ok(());
                }
                returned(tx, text, party, done, now).await
            })
        })
        .await?;
        self.settle_switch(ctx, party).await?;
        Ok(done)
    }

    /// What waits: switches and ways back that a stopped program left, what a system did
    /// not take yet, the end of the way back and the end of the old app.
    pub(crate) async fn switches(&self, ctx: &mut Context) -> Result<(), Fault> {
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<OpenSwitches>(()).await?) })
            })
            .await?;
        let now = self.now_ms();
        for (text, word, returning, since, attempt) in rows {
            let party = PartyId::parse(&text).map_err(|_| DAMAGED)?;
            if word == "switching" {
                if now.saturating_sub(since) < STALE {
                    continue;
                }
                self.give_up(ctx, &text, attempt).await?;
            }
            if returning {
                self.return_to_old(ctx, party, None).await?;
            } else {
                self.settle_switch(ctx, party).await?;
            }
        }
        self.end_of_old(ctx).await
    }

    /// MIG-068: the end is announced in time, or the old app does not end by it.
    async fn end_of_old(&self, ctx: &mut Context) -> Result<(), Fault> {
        let now = self.now_ms();
        let notice = i64::from(self.settings.end_notice_days().clamp(30, 365)).saturating_mul(DAY);
        let end = self.settings.old_app_end();
        let mark = end.map(|end| format!("end:{}", end.unix_millis()));
        let told = match &mark {
            None => None,
            Some(mark) => {
                ctx.read_boxed(|rx| {
                    Box::pin(async move { Ok::<_, Fault>(rx.optional::<NoticeAt>((mark,)).await?) })
                })
                .await?
            }
        };
        let mut announced = false;
        if let (Some(end), None) = (end, told)
            && end.unix_millis().saturating_sub(now) >= notice
        {
            announced = self.ports.new.announce_end(end).await.is_ok();
        }
        let ended = end.zip(told).is_some_and(|(end, (at,))| {
            let end = end.unix_millis();
            now >= end && end.saturating_sub(at) >= notice
        });
        let boundary = Boundary::new("migration.EndOfOld", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("migration.Switch"), |tx| {
            let mark = &mark;
            Box::pin(async move {
                if let Some(mark) = mark.as_ref().filter(|_| announced) {
                    tx.run::<AddNotice>((mark, now)).await?;
                }
                tx.run::<CloseOld>((now, ended)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}

/// The end of a way back: the old system leads, or the new one goes on.
async fn returned(
    tx: &mut Tx<'_>,
    text: &str,
    party: PartyId,
    done: bool,
    now: Instant,
) -> Result<(), Fault> {
    let row = tx
        .lock::<LockSwitch>(&[party_row(party)])
        .await?
        .into_iter()
        .next()
        .ok_or(DAMAGED)?;
    if row.0 != "new_leading" || !row.1 {
        return Ok(());
    }
    if !done {
        tx.run::<SetReturning>((text, false, false)).await?;
        return Ok(());
    }
    tx.run::<CommitReturn>((text,)).await?;
    let event = MigrationCustomerReturned {
        party_id: party,
        returned_at: now,
    };
    kit_events::write(tx, party, &MigrationEvent::CustomerReturned(event)).await?;
    Ok(())
}

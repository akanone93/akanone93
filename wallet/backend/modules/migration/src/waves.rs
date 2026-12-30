// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Launch in waves (MIG-070..077): the plan, the checklist and the decisions. Every change
//! takes the one row of the rollout first, so two decisions never pass each other.

use kit_contract::{Admitted, Code, Declared};
use kit_db::{Context, RowId, Tx};
use kit_errors::GeneralError;
use serde_json::{Value, json};

use crate::common::{made, page, token};
use crate::fault::{DAMAGED, Fault};
use crate::module::MigrationModule;
use crate::once::Once;
use crate::queries::{
    DecideWave, LaunchList, ListWaveRows, LockRollout, PlanWaveRow, PointRole, RunningWave,
    SetHalted, SetWave, SignPoint, WaveReady, WaveRow,
};
use crate::{
    AdvanceWaveRequest, AdvanceWaveResponse, GetLaunchListRequest, GetLaunchListResponse,
    GetWaveRequest, GetWaveResponse, ListWavesRequest, ListWavesResponse, MigrationError,
    MigrationEvent, MigrationLaunchPoint, MigrationRolloutStopped, MigrationWave,
    MigrationWaveChanged, PlanWaveRequest, PlanWaveResponse, ResumeRolloutRequest,
    ResumeRolloutResponse, SignLaunchPointRequest, SignLaunchPointResponse, StopRolloutRequest,
    StopRolloutResponse, op,
};

pub(crate) const ROLLOUT: RowId = RowId::new([0; 16]);
const NOT_READY: Fault = Fault::Own(MigrationError::WaveNotReady);
const DECIDER: &str = "wallet.migration.waves";
const SHARES: [u32; 7] = [0, 0, 10_000, 50_000, 200_000, 500_000, 1_000_000];
const HALF_DAYS: [u32; 7] = [7, 7, 4, 4, 7, 7, 15];

fn number_of(wave: u32) -> Result<i16, Fault> {
    let known = (1..=7).contains(&wave);
    i16::try_from(wave)
        .ok()
        .filter(|_| known)
        .ok_or(Fault::invalid("number"))
}

fn wave_value(number: i16, state: &str, share: i32) -> Value {
    json!({"number": number, "state": state, "sharePpm": share})
}

/// The wave as it is shown; one that was never planned is planned with nobody.
async fn shown(tx: &mut Tx<'_>, number: i16) -> Result<MigrationWave, Fault> {
    let row = tx.optional::<WaveRow>((number,)).await?;
    let (state, share) = row.unwrap_or_else(|| ("planned".to_owned(), 0));
    made(&wave_value(number, &state, share))
}

/// Takes the lock of the rollout; true while invitations are stopped.
pub(crate) async fn halted(tx: &mut Tx<'_>) -> Result<bool, Fault> {
    let rows = tx.lock::<LockRollout>(&[ROLLOUT]).await?;
    rows.first().map(|row| row.0).ok_or(DAMAGED)
}

async fn changed(tx: &mut Tx<'_>, number: i16, state: &str) -> Result<(), Fault> {
    tx.run::<SetWave>((number, state)).await?;
    let event = MigrationWaveChanged {
        wave_number: u32::try_from(number).map_err(|_| DAMAGED)?,
        state: Code::parse(state).map_err(|_| DAMAGED)?,
    };
    let subject = format!("wave:{number}");
    kit_events::write(tx, subject, &MigrationEvent::WaveChanged(event)).await?;
    Ok(())
}

/// Why invitations stop: a figure past its limit, or a person.
pub(crate) enum Cause<'a> {
    Figure(&'a str),
    Person(&'a str),
}

/// Stops invitations of every wave; those who switched stay (MIG-073, MIG-074).
pub(crate) async fn stop(
    tx: &mut Tx<'_>,
    number: i16,
    cause: Cause<'_>,
    was_halted: bool,
) -> Result<(), Fault> {
    let row = tx.optional::<WaveRow>((number,)).await?;
    if row.is_some_and(|row| row.0 == "open") {
        changed(tx, number, "stopped").await?;
    }
    if was_halted {
        return Ok(());
    }
    let (figure, person) = match cause {
        Cause::Figure(code) => (Some(code), None),
        Cause::Person(role) => (None, Some(role)),
    };
    tx.run::<SetHalted>((true, figure.map(|_| number), figure))
        .await?;
    let code = |text: Option<&str>| text.map(Code::parse).transpose().map_err(|_| DAMAGED);
    let event = MigrationRolloutStopped {
        wave_number: u32::try_from(number).map_err(|_| DAMAGED)?,
        figure_code: code(figure)?,
        person_role: code(person)?,
    };
    let subject = format!("wave:{number}");
    kit_events::write(tx, subject, &MigrationEvent::RolloutStopped(event)).await?;
    Ok(())
}

/// The two persons of a decision. One person who signs twice is one person.
pub(crate) fn two<O: Declared>(admitted: &Admitted<O>) -> Result<(String, String), Fault> {
    let signed = admitted.evidence().signed();
    let pair = signed.and_then(|s| Some((s.staff(), s.second()?)));
    let (first, second) = pair
        .filter(|(first, second)| first != second)
        .ok_or(Fault::General(GeneralError::ApprovalRequired))?;
    Ok((first.to_string(), second.to_string()))
}

pub(crate) async fn list(
    ctx: &mut Context,
    request: ListWavesRequest,
) -> Result<ListWavesResponse, Fault> {
    let after = request.cursor.map_or(Ok(0), |c| c.as_str().parse::<i16>());
    let after = after.map_err(|_| Fault::invalid("cursor"))?;
    let limit = page(request.page_size);
    let mut rows = ctx
        .read_boxed(|rx| {
            Box::pin(async move {
                let more = limit.saturating_add(1);
                Ok::<_, Fault>(rx.all::<ListWaveRows>((after, more)).await?)
            })
        })
        .await?;
    let size = usize::try_from(limit).map_err(|_| DAMAGED)?;
    let more = rows.len() > size;
    rows.truncate(size);
    let next_cursor = match rows.last().filter(|_| more) {
        Some(last) => Some(token(&last.0.to_string())?),
        None => None,
    };
    let waves = rows
        .iter()
        .map(|(number, state, share)| made(&wave_value(*number, state, *share)))
        .collect::<Result<_, _>>()?;
    Ok(ListWavesResponse { waves, next_cursor })
}

pub(crate) async fn get(
    ctx: &mut Context,
    request: GetWaveRequest,
) -> Result<GetWaveResponse, Fault> {
    let number = number_of(request.number)?;
    let row = ctx
        .read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.optional::<WaveRow>((number,)).await?) })
        })
        .await?;
    let (state, share) = row.ok_or(Fault::General(GeneralError::NotFound))?;
    let wave = made(&wave_value(number, &state, share))?;
    Ok(GetWaveResponse { wave })
}

impl MigrationModule {
    /// The institution of the request. Staff of another one decide nothing here.
    pub(crate) fn home<O: Declared>(&self, admitted: &Admitted<O>) -> Result<String, Fault> {
        let cell = admitted.principal().cell();
        let own = self.settings.institution() == Some(cell);
        own.then(|| cell.to_string())
            .ok_or(Fault::General(GeneralError::NotAllowed))
    }

    pub(crate) async fn launch_list(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetLaunchList>,
        request: GetLaunchListRequest,
    ) -> Result<GetLaunchListResponse, Fault> {
        let home = self.home(admitted)?;
        let after = request.cursor.map_or(Ok(0), |c| c.as_str().parse::<i16>());
        let after = after.map_err(|_| Fault::invalid("cursor"))?;
        let limit = page(request.page_size);
        let mut rows = ctx
            .read_boxed(|rx| {
                let home = &home;
                Box::pin(async move {
                    let more = limit.saturating_add(1);
                    Ok::<_, Fault>(rx.all::<LaunchList>((after, home, more)).await?)
                })
            })
            .await?;
        let size = usize::try_from(limit).map_err(|_| DAMAGED)?;
        let more = rows.len() > size;
        rows.truncate(size);
        let next_cursor = match rows.last().filter(|_| more) {
            Some(last) => Some(token(&last.0.to_string())?),
            None => None,
        };
        let points = rows
            .iter()
            .map(|(_, point, signed)| made(&json!({"point": point, "signed": signed})))
            .collect::<Result<Vec<MigrationLaunchPoint>, _>>()?;
        Ok(GetLaunchListResponse {
            points,
            next_cursor,
        })
    }

    pub(crate) async fn sign_point(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SignLaunchPoint>,
        request: SignLaunchPointRequest,
    ) -> Result<SignLaunchPointResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let home = self.home(admitted)?;
        let point = request.point.as_str();
        let row = tx.optional::<PointRole>((point,)).await?;
        let (role,) = row.ok_or(Fault::invalid("point"))?;
        let by = admitted.principal().name();
        if !self.settings.roles(&by).contains(&role) {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        let proof = request.proof_hash.as_str();
        tx.run::<SignPoint>((&home, point, &role, proof, &by))
            .await?;
        let point = made(&json!({"point": point, "signed": true}))?;
        once.keep(tx, SignLaunchPointResponse { point }).await
    }

    pub(crate) async fn plan(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PlanWave>,
        request: PlanWaveRequest,
    ) -> Result<PlanWaveResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        two(admitted)?;
        let home = self.home(admitted)?;
        let number = number_of(request.number)?;
        let at = usize::try_from(number.saturating_sub(1)).map_err(|_| DAMAGED)?;
        let top = SHARES.get(at).copied().ok_or(DAMAGED)?;
        let share = request.share_ppm;
        if share > top || (share == 0 && top > 0) {
            return Err(Fault::invalid("sharePpm"));
        }
        halted(tx).await?;
        let row = tx.optional::<WaveRow>((number,)).await?;
        if row.is_some_and(|row| row.0 != "planned") {
            return Err(NOT_READY);
        }
        let wave = u8::try_from(number).map_err(|_| DAMAGED)?;
        let floor = HALF_DAYS.get(at).copied().ok_or(DAMAGED)?;
        let days = self.settings.wave_days(wave).max(floor);
        let limits = self.settings.stop_limits();
        let int = |value: u32| i32::try_from(value).map_err(|_| DAMAGED);
        let params = (
            number,
            &*home,
            int(share)?,
            int(days)?,
            int(limits.success_min_ppm.clamp(970_000, 1_000_000))?,
            int(limits.crash_max_ppm.min(10_000))?,
            int(limits.complaints_max_ppm.min(5_000))?,
            int(limits.support_max_ppm.min(80_000))?,
        );
        tx.run::<PlanWaveRow>(params).await?;
        let wave = shown(tx, number).await?;
        once.keep(tx, PlanWaveResponse { wave }).await
    }

    /// Opens a planned wave or ends an open one, each as its own decision.
    pub(crate) async fn advance(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AdvanceWave>,
        request: AdvanceWaveRequest,
    ) -> Result<AdvanceWaveResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let (by, second) = two(admitted)?;
        self.home(admitted)?;
        let number = number_of(request.number)?;
        halted(tx).await?;
        let row = tx.optional::<WaveRow>((number,)).await?;
        let (state, _) = row.ok_or(Fault::General(GeneralError::NotFound))?;
        let (action, next) = match state.as_str() {
            "planned" => ("open", "open"),
            "open" => ("done", "done"),
            _ => return Err(NOT_READY),
        };
        if tx.optional::<WaveReady>((number,)).await? != Some((true,)) {
            return Err(NOT_READY);
        }
        tx.run::<DecideWave>((number, action, &by, Some(&second), DECIDER))
            .await?;
        changed(tx, number, next).await?;
        let wave = shown(tx, number).await?;
        once.keep(tx, AdvanceWaveResponse { wave }).await
    }

    pub(crate) async fn resume_waves(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ResumeRollout>,
        request: ResumeRolloutRequest,
    ) -> Result<ResumeRolloutResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let (by, second) = two(admitted)?;
        self.home(admitted)?;
        let number = number_of(request.number)?;
        if !halted(tx).await? {
            return Err(NOT_READY);
        }
        let row = tx.optional::<WaveRow>((number,)).await?;
        let (state, _) = row.ok_or(Fault::General(GeneralError::NotFound))?;
        // The stopped wave is the one to resume; between waves the figures of the last count.
        if let Some((last, last_state, fault)) = tx.optional::<RunningWave>(()).await?
            && (!fault.is_empty() || (last_state == "stopped" && last != number))
        {
            return Err(NOT_READY);
        }
        tx.run::<DecideWave>((number, "resume", &by, Some(&second), DECIDER))
            .await?;
        if state == "stopped" {
            changed(tx, number, "open").await?;
        }
        tx.run::<SetHalted>((false, None, None)).await?;
        let wave = shown(tx, number).await?;
        once.keep(tx, ResumeRolloutResponse { wave }).await
    }

    /// Stops at any time, whatever the state of the named wave (MIG-074).
    pub(crate) async fn stop_waves(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::StopRollout>,
        request: StopRolloutRequest,
    ) -> Result<StopRolloutResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        self.home(admitted)?;
        let number = number_of(request.number)?;
        let was = halted(tx).await?;
        // Whichever wave is named, the one that runs is stopped.
        let running = tx.optional::<RunningWave>(()).await?;
        let target = running.map_or(number, |row| row.0);
        let by = admitted.principal().name();
        tx.run::<DecideWave>((target, "stop", &by, None, "wallet.migration.stop"))
            .await?;
        stop(tx, target, Cause::Person("migration_stop"), was).await?;
        let wave = shown(tx, number).await?;
        once.keep(tx, StopRolloutResponse { wave }).await
    }
}

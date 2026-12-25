// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Setting a stop. It is saved first; nothing else is waited for.

use core::fmt::Write as _;
use core::time::Duration;
use kit_flow::{Boundary, Moment};

use kit_contract::{Admitted, Channel, Code, Evidence, Principal};
use kit_db::{Cause, Context, RowId, Tx};
use kit_ids::PartyId;

use crate::fault::Fault;
use crate::module::{TrustModule, row};
use crate::once::Once;
use crate::ports::Ports;
use crate::queries::{
    EnsureProtection, InsertSteps, Keep, LockProtection, LockSource, NoteSource, SourceStops,
    StartStop, StopRow,
};
use crate::steps::Which;
use crate::tell::tell;
use crate::{
    SetEmergencyStopRequest, SetEmergencyStopResponse, TrustEmergencyStopSet, TrustError,
    TrustEvent, TrustStep, TrustStepState, TrustStop, TrustStopBy, TrustStopReason, op,
};

pub(crate) const SET: &str = "trust.SetEmergencyStop";

/// A stop that somebody asks for.
pub(crate) struct NewStop {
    pub(crate) by: TrustStopBy,
    pub(crate) channel: &'static str,
    pub(crate) reason: TrustStopReason,
    pub(crate) device: Option<RowId>,
    pub(crate) session: Option<RowId>,
    /// Only where the stop was set on a signed-in phone, which alone can take it back.
    pub(crate) undo: Option<i64>,
}

/// What the request found.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Saved {
    Started,
    Present,
    /// It was being lifted and is kept.
    Kept,
}

/// The lock of one party's protection; the row is made if there is none.
pub(crate) async fn hold(tx: &mut Tx<'_>, party: RowId) -> Result<(), Fault> {
    tx.run::<EnsureProtection>((party,)).await?;
    tx.lock::<LockProtection>(&[party]).await?;
    Ok(())
}

/// Saves a stop with its steps and tells of it, or keeps the one that is there.
pub(crate) async fn save(tx: &mut Tx<'_>, whose: PartyId, new: &NewStop) -> Result<Saved, Fault> {
    let party = row(whose.to_bytes());
    hold(tx, party).await?;
    let state = tx.optional::<StopRow>((party,)).await?;
    let state = state.ok_or(Fault::Damaged("protection"))?.0;
    match state.as_str() {
        "active" => Ok(Saved::Present),
        "lifting" => {
            tx.run::<Keep>((party,)).await?;
            Ok(Saved::Kept)
        }
        "none" => {
            let by = (new.by.code(), new.channel, new.reason.code());
            let params = (party, by.0, by.1, by.2, new.device, new.session, new.undo);
            let (no, _) = tx
                .optional::<StartStop>(params)
                .await?
                .ok_or(Fault::Damaged("stop"))?;
            tx.run::<InsertSteps>((party, no)).await?;
            let channel = Code::parse(new.channel).map_err(|_| Fault::Damaged("channel"))?;
            let event = TrustEvent::EmergencyStopSet(TrustEmergencyStopSet {
                party_id: whose,
                stop_by: new.by,
                channel,
                reason: new.reason,
                order_id: None,
            });
            tell(tx, whose, event).await?;
            Ok(Saved::Started)
        }
        _ => Err(Fault::Damaged("state")),
    }
}

/// `TRS-081`: counts a stop without a signed request against its source.
pub(crate) async fn count_source(tx: &mut Tx<'_>, mac: &[u8], most: u32) -> Result<(), Fault> {
    let name = hex(mac);
    tx.optional::<LockSource>((&name,)).await?;
    let found = tx.optional::<SourceStops>((mac,)).await?;
    if found.is_none_or(|(count,)| count >= i64::from(most)) {
        return Err(TrustError::HelperRefused.into());
    }
    tx.run::<NoteSource>((mac,)).await?;
    Ok(())
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        // Writing into a string cannot fail.
        write!(text, "{byte:02x}").ok();
        text
    })
}

pub(crate) fn channel(principal: &Principal) -> &'static str {
    match principal.channel() {
        Channel::App => "app",
        Channel::Ussd => "ussd",
        Channel::Ops => "ops",
        Channel::Business => "business",
        Channel::Partner => "partner",
        Channel::System => "system",
    }
}

pub(crate) fn confirmed(stop: &TrustStop) -> bool {
    [TrustStep::Payments, TrustStep::Exits]
        .iter()
        .all(|wanted| {
            let found = stop.steps.iter().find(|s| s.step == *wanted);
            found.is_some_and(|s| s.state == TrustStepState::Done)
        })
}

impl<P: Ports> TrustModule<P> {
    pub(crate) async fn set_stop(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetEmergencyStop>,
        request: SetEmergencyStopRequest,
    ) -> Result<SetEmergencyStopResponse, Fault> {
        let principal = admitted.principal();
        let helper = [
            request.stop_code.is_some(),
            request.date_of_birth.is_some(),
            request.document_suffix.is_some(),
        ];
        if request.phone_number.is_some() && principal.staff_id().is_none() {
            return self.helper_stop(ctx, admitted, request).await;
        }
        if request.phone_number.is_some() || helper.contains(&true) {
            return Err(Fault::invalid("phoneNumber"));
        }
        let (party, by) = self.whose(principal, request.party_id).await?;
        let once = Once::of(&self.keys, admitted, &request, &party.to_string())?;
        if let Some(first) = self.claim(ctx, &once, SET).await? {
            return Ok(first);
        }
        let done = self.stop_own(ctx, principal, (party, by), &request).await;
        self.finish(ctx, &once, SET, done).await
    }

    pub(crate) fn new_stop(
        principal: &Principal,
        by: TrustStopBy,
        reason: Option<TrustStopReason>,
        undo_time: Duration,
    ) -> NewStop {
        let session = match principal.evidence() {
            Evidence::Session(s) | Evidence::Approval(s, _) => Some(row(s.id().to_bytes())),
            _ => None,
        };
        let device = principal.device().map(|d| row(d.id.to_bytes()));
        // The phone that set the stop takes it back, signed in at the time or not (`TRS-014`);
        // the undo itself asks for `approve`.
        let own = by != TrustStopBy::Staff && device.is_some();
        NewStop {
            by,
            channel: channel(principal),
            reason: reason.unwrap_or(TrustStopReason::Other),
            device,
            session,
            undo: own.then(|| i64::try_from(undo_time.as_secs()).unwrap_or(0)),
        }
    }

    async fn stop_own(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        whom: (PartyId, TrustStopBy),
        request: &SetEmergencyStopRequest,
    ) -> Result<SetEmergencyStopResponse, Fault> {
        // Setting a stop never waits for an answer it needs: without settings, the defaults.
        let settings = self.settings().await.unwrap_or_default();
        let new = Self::new_stop(principal, whom.1, request.reason, settings.undo_time);
        let party = whom.0;
        let source = principal.staff_id().map(|staff| format!("staff:{staff}"));
        let mac = source
            .as_ref()
            .map(|source| self.keys.mac("source", &[source.as_bytes()]));
        self.boundaries.step_boundary(Boundary::new(
            "trust.stop",
            "stop_own 1",
            Moment::BeforeChange,
        ));
        let saved = ctx
            .transaction_boxed(Cause::operation(SET), |tx| {
                let (new, mac) = (&new, &mac);
                Box::pin(async move {
                    if let Some(mac) = mac {
                        count_source(tx, mac, settings.stops_per_network).await?;
                    }
                    save(tx, party, new).await
                })
            })
            .await;
        if let (Err(Fault::Own(TrustError::HelperRefused)), Some(source)) = (&saved, &source) {
            self.report(source).await;
        }
        let saved = saved?;
        let which = Which::Party(row(party.to_bytes()));
        self.run_steps(ctx, which, self.timing.step).await?;
        let asking = principal.device().map(|d| d.id);
        let stop = self.present(ctx, party, asking).await?;
        if saved != Saved::Present && !confirmed(&stop) {
            return Err(TrustError::StopNotConfirmed.into());
        }
        Ok(SetEmergencyStopResponse {
            received: true,
            stop: Some(stop),
        })
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The way of a helper (`TRS-015`): the same answer in the same time, right or wrong.

use kit_class::Purpose;
use kit_contract::Admitted;
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::fault::Fault;
use crate::module::{TrustModule, row};
use crate::once::Once;
use crate::ports::{Ports, Settings};
use crate::queries::{CodeOf, LockNumber, NoteTry, UseCode, WrongTries};
use crate::secrets::same;
use crate::steps::Which;
use crate::stop::{NewStop, SET, channel, count_source, hex, save};
use crate::{
    SetEmergencyStopRequest, SetEmergencyStopResponse, TrustError, TrustStopBy, TrustStopReason, op,
};

struct Checking;

impl Purpose for Checking {
    fn name(&self) -> &'static str {
        "check_stop_helper"
    }
}

/// What a helper has given, and what the owners of persons know of it.
struct Given {
    number: Vec<u8>,
    code: Option<String>,
    data: bool,
    by_number: Option<PartyId>,
    by_data: Option<PartyId>,
}

const RECEIVED: SetEmergencyStopResponse = SetEmergencyStopResponse {
    received: true,
    stop: None,
};

/// One attempt, in its transaction: the stop is saved if the proof holds and the number has
/// attempts left. The same statements run whatever is right.
async fn attempt(
    tx: &mut kit_db::Tx<'_>,
    keys: &crate::Keys,
    given: &Given,
    (stop, settings): (&NewStop, Settings),
) -> Result<Option<PartyId>, Fault> {
    let name = hex(&given.number);
    tx.optional::<LockNumber>((&name,)).await?;
    let wrong = tx.optional::<WrongTries>((&given.number,)).await?;
    let wrong = wrong.map_or(i64::MAX, |(count,)| count);
    let holder = given.by_number.map_or([0; 16], PartyId::to_bytes);
    let stored = tx.optional::<CodeOf>((row(holder),)).await?;
    let stored = stored.and_then(|(mac,)| mac);
    let code = given.code.as_deref().unwrap_or_default();
    let mac = keys.mac("code", &[&holder, code.as_bytes()]);
    let fits = stored.is_some_and(|stored| same(&stored, &mac));
    let by_code = given.by_number.filter(|_| fits && given.code.is_some());
    let by_data = given.by_data.filter(|_| given.data);
    let right = by_code.or(by_data);
    tx.run::<NoteTry>((&given.number, right.is_none())).await?;
    let open = wrong < i64::from(settings.stop_code_tries);
    let Some(party) = right.filter(|_| open) else {
        return Ok(None);
    };
    save(tx, party, stop).await?;
    if by_code == Some(party) {
        tx.run::<UseCode>((row(party.to_bytes()),)).await?;
    }
    Ok(Some(party))
}

impl<P: Ports> TrustModule<P> {
    pub(crate) async fn helper_stop(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetEmergencyStop>,
        request: SetEmergencyStopRequest,
    ) -> Result<SetEmergencyStopResponse, Fault> {
        // The answer never comes before this time has passed, whatever was found.
        let floor = tokio::time::sleep(self.timing.helper);
        let (done, ()) = tokio::join!(self.helper_attempt(ctx, admitted, &request), floor);
        done
    }

    pub(crate) async fn report(&self, source: &str) {
        self.boundaries.step_boundary(Boundary::new(
            "trust.helper",
            "report 1",
            Moment::BeforeSending,
        ));
        let report = self.ports.report_flood(source);
        // A report that does not arrive changes nothing: the request is refused either way.
        tokio::time::timeout(self.timing.question, report)
            .await
            .ok();
    }

    async fn given(&self, request: &SetEmergencyStopRequest) -> Given {
        let reveal = |text: Option<&kit_contract::PersonalText>| {
            text.map_or_else(String::new, |t| t.reveal_for(&Checking).clone())
        };
        let mut number = reveal(request.phone_number.as_ref());
        number.retain(|c| c.is_ascii_digit() || c == '+');
        let born = reveal(request.date_of_birth.as_ref());
        let suffix = reveal(request.document_suffix.as_ref());
        let by_number = self.ask(self.ports.party_of_number(&number)).await;
        let by_data = self.ports.party_of_identity(&number, &born, &suffix);
        let by_data = self.ask(by_data).await;
        Given {
            number: self.keys.mac("number", &[number.as_bytes()]),
            code: request.stop_code.as_ref().map(|c| c.as_str().to_owned()),
            data: !born.is_empty() && !suffix.is_empty(),
            by_number,
            by_data,
        }
    }

    async fn helper_attempt(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetEmergencyStop>,
        request: &SetEmergencyStopRequest,
    ) -> Result<SetEmergencyStopResponse, Fault> {
        let principal = admitted.principal();
        let shaped = request.stop_code.is_some()
            || request.date_of_birth.is_some() && request.document_suffix.is_some();
        if !shaped || request.party_id.is_some() {
            return Err(Fault::invalid("stopCode"));
        }
        // Without a known source the limit of TRS-081 cannot be kept.
        let source = self.ask(self.ports.source_of(principal)).await;
        let source = source.ok_or(TrustError::HelperRefused)?;
        let given = self.given(request).await;
        let settings = self.settings().await.unwrap_or_default();
        let mac = self.keys.mac("source", &[source.as_bytes()]);
        let once = Once::of(&self.keys, admitted, request, &hex(&mac))?;
        let stop = NewStop {
            by: TrustStopBy::Helper,
            channel: channel(principal),
            reason: request.reason.unwrap_or(TrustStopReason::Other),
            device: None,
            session: None,
            undo: None,
        };
        self.boundaries.step_boundary(Boundary::new(
            "trust.helper",
            "helper_attempt 1",
            Moment::BeforeChange,
        ));
        let done = ctx
            .transaction_boxed(Cause::operation(SET), |tx| {
                let (once, mac, given, stop) = (&once, &mac, &given, &stop);
                let keys = &self.keys;
                Box::pin(async move {
                    if once.first::<SetEmergencyStopResponse>(tx).await?.is_some() {
                        return Ok::<_, Fault>(None);
                    }
                    count_source(tx, mac, settings.stops_per_network).await?;
                    let stopped = attempt(tx, keys, given, (stop, settings)).await?;
                    once.keep(tx, &RECEIVED).await?;
                    Ok(stopped)
                })
            })
            .await;
        if let Err(Fault::Own(TrustError::HelperRefused)) = &done {
            self.report(&source).await;
        }
        if let Some(party) = done? {
            let which = Which::Party(row(party.to_bytes()));
            let limit = self.timing.helper.checked_div(2).unwrap_or_default();
            // A step that cannot be run now is repeated by the sweep; the answer stays the same.
            self.run_steps(ctx, which, limit).await.ok();
        }
        Ok(RECEIVED)
    }
}

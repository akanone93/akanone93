// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The stop code (`TRS-016`): it can set a stop and nothing else.

use kit_contract::{Admitted, Token};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::fault::Fault;
use crate::module::{TrustModule, row};
use crate::once::Once;
use crate::ports::Ports;
use crate::queries::{EndCode, MakeCode, UseApproval};
use crate::secrets::stop_code;
use crate::{
    CreateStopCodeRequest, CreateStopCodeResponse, EndStopCodeRequest, EndStopCodeResponse, op,
};

async fn make(
    tx: &mut Tx<'_>,
    once: &Once,
    (party, approval): (PartyId, [u8; 16]),
    mac: &[u8],
) -> Result<CreateStopCodeResponse, Fault> {
    if let Some(first) = once.first(tx).await? {
        return Ok(first);
    }
    if tx.run::<UseApproval>((row(approval), "stop_code")).await? != 1 {
        return Err(Fault::General(GeneralError::ApprovalRequired));
    }
    let (at,) = tx
        .optional::<MakeCode>((row(party.to_bytes()), mac))
        .await?
        .ok_or(Fault::Damaged("code"))?;
    let answer = CreateStopCodeResponse {
        stop_code: None,
        created_at: at.0,
    };
    once.keep(tx, &answer).await?;
    Ok(answer)
}

impl<P: Ports> TrustModule<P> {
    /// The person of the session, on a phone that may remove a protection (`TRS-019`).
    async fn standing_owner(
        &self,
        ctx: &mut Context,
        principal: &kit_contract::Principal,
    ) -> Result<PartyId, Fault> {
        let party = principal
            .party()
            .ok_or(Fault::General(GeneralError::NotAuthenticated))?;
        let stopped = self.protection(ctx, party).await?;
        let stopped = stopped.and_then(|stop| stop.stopped_at);
        let device = principal.device().map(|d| d.id);
        self.phone_stands(party, device, stopped).await?;
        Ok(party)
    }

    pub(crate) async fn make_code(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CreateStopCode>,
        request: CreateStopCodeRequest,
    ) -> Result<CreateStopCodeResponse, Fault> {
        let principal = admitted.principal();
        let approval = admitted.evidence().approval();
        let approval = approval.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
        let approval = approval.id().to_bytes();
        let party = self.standing_owner(ctx, principal).await?;
        let once = Once::of(&self.keys, admitted, &request, &party.to_string())?;
        let code = stop_code(&*self.random);
        let mac = self.keys.mac("code", &[&party.to_bytes(), code.as_bytes()]);
        self.boundaries.step_boundary(Boundary::new(
            "trust.code",
            "make_code 1",
            Moment::BeforeChange,
        ));
        let made = ctx
            .transaction_boxed(Cause::operation("trust.CreateStopCode"), |tx| {
                let (once, mac) = (&once, &mac);
                Box::pin(async move { make(tx, once, (party, approval), mac).await })
            })
            .await?;
        // Only the request that made the code shows it: a repeat finds the answer without it.
        let fresh = self.stored_code(ctx, party).await? == Some(mac);
        let code = Token::parse(&code).map_err(|_| Fault::Damaged("code"))?;
        Ok(CreateStopCodeResponse {
            stop_code: fresh.then_some(code),
            ..made
        })
    }

    async fn stored_code(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<Option<Vec<u8>>, Fault> {
        let id = row(party.to_bytes());
        ctx.read_boxed(|rx| {
            Box::pin(async move {
                let found = rx.optional::<crate::queries::CodeOf>((id,)).await?;
                Ok::<_, Fault>(found.and_then(|(mac,)| mac))
            })
        })
        .await
    }

    pub(crate) async fn end_code(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::EndStopCode>,
        request: EndStopCodeRequest,
    ) -> Result<EndStopCodeResponse, Fault> {
        let party = self.standing_owner(ctx, admitted.principal()).await?;
        let once = Once::of(&self.keys, admitted, &request, &party.to_string())?;
        self.boundaries.step_boundary(Boundary::new(
            "trust.code",
            "end_code 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("trust.EndStopCode"), |tx| {
            let once = &once;
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok::<_, Fault>(first);
                }
                tx.run::<EndCode>((row(party.to_bytes()),)).await?;
                let answer = EndStopCodeResponse {};
                once.keep(tx, &answer).await?;
                Ok(answer)
            })
        })
        .await
    }
}

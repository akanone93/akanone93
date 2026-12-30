// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What stands in the way of closing an account, and what ends with it (`TRS-085`).

use kit_contract::shared::closure::{
    self, CloseRequest, CloseResponse, Obligation, ObligationKind,
};
use kit_contract::{Admitted, Code, EntityRef};
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::TrustRelationState;
use crate::fault::Fault;
use crate::module::{TrustModule, row};
use crate::once::Once;
use crate::ports::Ports;
use crate::push::told;
use crate::queries::{CloseRelations, EndCode, KeptFrom, OwnObligations};
use crate::report_view::report_id;
use crate::stop::hold;

const CLOSE: &str = "trust.Close";

fn obligation(action: &str, reference: Option<EntityRef>) -> Result<Obligation, Fault> {
    Ok(Obligation {
        kind: ObligationKind::Other,
        reference,
        action: Code::parse(action).map_err(|_| Fault::Damaged("action"))?,
    })
}

impl<P: Ports> TrustModule<P> {
    /// Open reports, and kept amounts on either side. An amount kept from the party is named
    /// without its report: the receiver learns nothing of who reported.
    pub(crate) async fn obligations_of(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<Vec<Obligation>, Fault> {
        let id = row(party.to_bytes());
        let (reports, kept) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let reports = rx.all::<OwnObligations>((id,)).await?;
                    let kept = rx.optional::<KeptFrom>((id,)).await?;
                    Ok::<_, Fault>((reports, kept))
                })
            })
            .await?;
        let mut found = Vec::new();
        for (report,) in reports {
            let report = report_id(report)?.to_string();
            let report = EntityRef::parse(&report).map_err(|_| Fault::Damaged("report"))?;
            found.push(obligation("trust.GetReport", Some(report))?);
        }
        if kept.is_none_or(|(kept,)| kept) {
            found.push(obligation("trust.GetSecurityOverview", None)?);
        }
        Ok(found)
    }

    /// Ends the relations on both sides and the stop code. A repeat gets the first answer.
    pub(crate) async fn close_party(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<closure::op::Close>,
        request: CloseRequest,
    ) -> Result<CloseResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, "")?;
        if let Some(first) = self.claim(ctx, &once, CLOSE).await? {
            return Ok(first);
        }
        let party = request.party_id;
        self.boundaries.step_boundary(Boundary::new(
            "trust.closing",
            "close_party 1",
            Moment::BeforeChange,
        ));
        let done = ctx.transaction_boxed(Cause::operation(CLOSE), |tx| {
            Box::pin(async move {
                let id = row(party.to_bytes());
                hold(tx, id).await?;
                let ended = tx.all::<CloseRelations>((id,)).await?;
                told(tx, &ended, TrustRelationState::Ended).await?;
                tx.run::<EndCode>((id,)).await?;
                Ok::<_, Fault>(CloseResponse {})
            })
        });
        let done = done.await;
        self.finish(ctx, &once, CLOSE, done).await
    }
}

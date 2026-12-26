// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The masked name behind a code that a person shows (W-0022, P1 9), for a member of staff
//! with its own right and a reason. Every answer is recorded before it leaves, the code is not
//! used up, and a member of staff never asks for the own name or that of a relative.

use kit_contract::{Admitted, Halt};
use kit_db::{Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, PartyId, StaffId};
use pin::PinApi;

use crate::module::{Fault, Outside, SignIn, row};
use crate::once::Intention;
use crate::presence::{LABEL, WRONG_CODE};
use crate::queries::{AddCodeView, PersonCodeOf};
use crate::{GetCodeOwnerRequest, GetCodeOwnerResponse, IdentityError, op};

impl<P: PinApi<Store = kit_contract::NoStore>, O: Outside> SignIn<P, O> {
    /// `identity.GetCodeOwner`.
    ///
    /// # Errors
    /// `WLT-1424` for a wrong, late or used code and one whose person is not known,
    /// `WLT-1423` for the own name or that of a relative, also where that is not known.
    pub async fn get_code_owner(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetCodeOwner>,
        request: GetCodeOwnerRequest,
    ) -> Result<GetCodeOwnerResponse, Halt<IdentityError>> {
        let intention = self.intention(admitted, &request);
        let intention = intention.map_err(|fault| Halt::from(fault.refusal()))?;
        let done = async {
            let signed = admitted.evidence().signed();
            let staff = signed.ok_or(GeneralError::NotAllowed)?.staff();
            let (recovery, party) = self.live_code(ctx, request.code.as_str()).await?;
            if self.outside.related_to(staff, party).await != Some(false) {
                return Err(Fault::Refused(IdentityError::SamePerson));
            }
            let name = self.outside.masked_name(party).await;
            let masked_name = name.ok_or_else(Fault::damaged)?;
            let reason = request.reason_code.as_str();
            self.record_view(ctx, (recovery, party, staff), reason, &intention)
                .await?;
            Ok::<_, Fault>(GetCodeOwnerResponse { masked_name })
        };
        done.await.map_err(|fault| Halt::from(fault.refusal()))
    }

    /// The open recovery and the person of a code that is neither used nor late.
    async fn live_code(&self, ctx: &mut Context, code: &str) -> Result<(RowId, PartyId), Fault> {
        let hash = self.secrets.hash(LABEL, &[code.as_bytes()]);
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<PersonCodeOf>((&hash[..], &hash[..])).await;
                    found.map_err(Fault::from)
                })
            })
            .await?;
        let (id, used) = found.ok_or(WRONG_CODE)?;
        if used {
            return Err(WRONG_CODE);
        }
        let approval = ApprovalId::from_bytes(*id.as_bytes()).map_err(|_| Fault::damaged())?;
        let found = self.recovery(ctx, approval).await?;
        if !found.open() {
            return Err(WRONG_CODE);
        }
        let party = match found.party {
            Some(party) => Some(party),
            None => self.owner_of_phone(ctx, &found).await?,
        };
        Ok((id, party.ok_or(WRONG_CODE)?))
    }

    async fn record_view(
        &self,
        ctx: &mut Context,
        (recovery, party, staff): (RowId, PartyId, StaffId),
        reason: &str,
        intention: &Intention,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "identity.GetCodeOwner",
            "record_code_view",
            Moment::BeforeChange,
        ));
        let (party, staff) = (row(party.to_bytes()), row(staff.to_bytes()));
        ctx.transaction_boxed(Cause::operation("identity.GetCodeOwner"), |tx| {
            Box::pin(async move {
                tx.run::<AddCodeView>((recovery, party, staff, reason))
                    .await?;
                intention.ends_with(tx, None).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}

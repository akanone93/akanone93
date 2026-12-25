// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signals of what another part has refused (identity.md §15, `IDN-123`). A repeat notes
//! nothing again, and no signal holds a number, an envelope or a PIN.

use kit_contract::{Halted, PersonalText};
use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{DeviceId, PartyId, SessionId};

use crate::IdentityError;
use crate::module::{Fault, Outside, SignIn, row};
use crate::queries::{AddNoted, AddPinLocked, LockAccessAlone};
use crate::tell::tell;

/// `WLT-1353` and `WLT-1356` of the PIN service.
const PIN_LOCKED: u16 = 1353;
const ENVELOPE_INVALID: u16 = 1356;

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// Notes what a refusal of the PIN service tells about the person.
    pub(crate) async fn pin_refused(
        &self,
        ctx: &mut Context,
        (party, device): (PartyId, Option<DeviceId>),
        envelope: &str,
        halted: &Halted,
    ) -> Result<(), Fault> {
        let Halted::Refused(refused) = halted else {
            return Ok(());
        };
        let person = row(party.to_bytes());
        let device = device.map(|device| row(device.to_bytes()));
        match refused.failure.code().number() {
            PIN_LOCKED => note_lock(&self.boundaries, ctx, person, device).await,
            ENVELOPE_INVALID => {
                let once = self.secrets.hash("envelope", &[envelope.as_bytes()]);
                let of = (None, device, None);
                note(
                    &self.boundaries,
                    ctx,
                    ("envelope_refused", person),
                    of,
                    once,
                )
                .await
            }
            _ => Ok(()),
        }
    }

    /// `number` is refused after a change of SIM and, where it needs an answer, without one.
    /// The refusal is a signal of the person of the number. Where nobody is known yet it is
    /// looked up and a row is written also for no person, so that both take the same time.
    pub(crate) async fn sim_noted(
        &self,
        ctx: &mut Context,
        phone: &PersonalText,
        (party, session): (Option<PartyId>, SessionId),
    ) -> Result<(), Fault> {
        let Some(kind) = self.sim_fault(phone).await else {
            return Ok(());
        };
        let party = match party {
            Some(party) => Some(party),
            None => self.outside.person_of(phone).await,
        };
        let person = party.map_or_else(|| row([0; 16]), |party| row(party.to_bytes()));
        let once = self
            .secrets
            .hash("sim", &[&session.to_bytes(), kind.as_bytes()]);
        // A recovery that staff started has no sign-in of this number.
        let of = (None, None, None);
        note(&self.boundaries, ctx, (kind, person), of, once).await?;
        Err(IdentityError::SmsCodeNotAccepted.into())
    }
}

async fn note_lock(
    bounds: &Boundaries,
    ctx: &mut Context,
    person: RowId,
    device: Option<RowId>,
) -> Result<(), Fault> {
    bounds.step_boundary(Boundary::new(
        "identity.noted",
        "note_lock 1",
        Moment::BeforeChange,
    ));
    ctx.transaction_boxed(Cause::operation("identity.VerifyApproval"), |tx| {
        Box::pin(async move {
            tx.lock::<LockAccessAlone>(&[person]).await?;
            tx.run::<AddPinLocked>((person, None, device)).await?;
            tell(tx).await?;
            Ok::<_, Fault>(())
        })
    })
    .await
}

/// One signal for one cause; `once` is the keyed hash that names the cause.
async fn note(
    bounds: &Boundaries,
    ctx: &mut Context,
    (kind, person): (&'static str, RowId),
    (session, device, approval): (Option<RowId>, Option<RowId>, Option<RowId>),
    once: [u8; 32],
) -> Result<(), Fault> {
    bounds.step_boundary(Boundary::new(
        "identity.noted",
        "note 1",
        Moment::BeforeChange,
    ));
    ctx.transaction_boxed(Cause::operation("identity.AddProof"), |tx| {
        Box::pin(async move {
            let values = (
                kind,
                person,
                session,
                device,
                None,
                approval,
                Some(&once[..]),
            );
            tx.run::<AddNoted>(values).await?;
            Ok::<_, Fault>(())
        })
    })
    .await
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one change that completes a recovery (`IDN-103`) and what follows it outside.

use kit_contract::{Base64, PersonalText};
use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{DeviceId, Instant, PartyId};
use pin::{PinApi, PinPurpose};

use crate::stops::Gives;
use crate::complete::{Case as PinCase, Confirmed};
use crate::guardian::Agreed;
use crate::jobs::end_phone_later;
use crate::kept::Kept;
use crate::module::{Fault, Outside, SignIn, row, unanswered};
use crate::newphone::{Pending, add_phone};
use crate::queries::{BindPhone, CancelOpenApprovals, CompleteRecovery, CountedPhones};
use crate::queries::{DropPending, EndPayerCodes, EndSessions, EnrolmentWaiting, ForgetNewPhone};
use crate::queries::{LiveSessions, LockAccessAlone, LockDeviceAlone, LockRecovery, LockSession};
use crate::queries::{OpenAccess, RemoveOtherPhones, StartRecoveryCooling, TrustDevice};
use crate::recovery::{NOT_POSSIBLE, Recovery};
use crate::tell::tell;
use crate::{IdentityError, IdentityRecoveryCase as Case, IdentitySealedPin, IdentityWay};

/// What makes a new phone trusted: its keys and the confirmation with the PIN.
pub(crate) struct Enrolment {
    pending: Pending,
    confirmed: Confirmed,
}

/// The numbers that the change needs.
#[derive(Clone, Copy)]
struct Limits {
    cooling: i32,
    persons: i32,
}

impl<P: PinApi<Store = kit_contract::NoStore>, O: Outside> SignIn<P, O> {
    /// For a new phone, the confirmation over its keys: the PIN service compares the new PIN
    /// over them and signs, and what it says is checked here.
    pub(crate) async fn enrolment_of(
        &self,
        ctx: &mut Context,
        found: &Recovery,
        kept: &Kept,
        deadline: Instant,
    ) -> Result<Option<Enrolment>, Fault> {
        let Some([envelope, content, shown, signature]) = &kept.confirmation else {
            return Ok(None);
        };
        let party = found.party.ok_or_else(Fault::damaged)?;
        let session = found.session.ok_or_else(Fault::damaged)?;
        let pending = self.pending_of(ctx, session).await?;
        let pending = pending.ok_or_else(Fault::damaged)?;
        let (phone, binding, facts) = pending.enrolment(party, (&found.id, found.expires_at))?;
        let parsed = |text: &str| Base64::parse(text).map_err(|_| Fault::damaged());
        let sealed = IdentitySealedPin {
            envelope: parsed(envelope)?,
            content: parsed(content)?,
            shown: parsed(shown)?,
            signature: Some(parsed(signature)?),
            ussd_input: None,
            to_name: None,
        };
        let case = PinCase {
            content: proofs::content(&facts, &binding, proofs::Channel::App)
                .map_err(|_| Fault::damaged())?,
            purpose: PinPurpose::Approve,
            proofs: self.proofs_of(ctx, found, &kept.kinds).await?,
            recovery: Some(found.id),
        };
        let step = (found.id.to_bytes(), "identity.CompleteRecovery");
        let sent = self
            .with_pin(ctx, deadline, step, case, (&phone, &sealed))
            .await?;
        sent.check(facts, &binding, (&phone.person, &self.trust, self.now()?))?;
        let confirmed = Confirmed {
            party,
            device: phone.device,
            key: phone.thumbprint,
            way: IdentityWay::Pin,
            evidence: sent.write().ok_or_else(Fault::damaged)?,
            used: self.secrets.hash("confirmed", &[sent.content.as_bytes()]),
        };
        Ok(Some(Enrolment { pending, confirmed }))
    }

    /// Phone, sessions, approvals, payer code, cooling-off and the state, all or none.
    pub(crate) async fn switch_phone(
        &self,
        ctx: &mut Context,
        found: &Recovery,
        kept: &Kept,
        (enrolment, guardian): (Option<&Enrolment>, Option<&Agreed>),
    ) -> Result<(), Fault> {
        let party = found.party.ok_or_else(Fault::damaged)?;
        let limits = Limits {
            cooling: i32::try_from(self.settings.cooling_off_seconds).unwrap_or(i32::MAX),
            persons: i32::from(self.settings.max_persons_per_device),
        };
        let platform = match enrolment {
            Some(new) => self.outside.platform_device(&new.pending.public).await,
            None => None,
        };
        let (key, case, device) = (found.row(), found.case, kept.device);
        let session = found.session.map(|session| row(session.to_bytes()));
        let basis: Vec<String> = kept
            .kinds
            .iter()
            .map(|kind| kind.code().to_owned())
            .chain(["pin".to_owned()])
            .collect();
        self.boundaries.step_boundary(Boundary::new(
            "identity.switch",
            "switch_phone 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.CompleteRecovery"), |tx| {
            let (basis, platform) = (basis.clone(), platform.clone());
            let guardian = guardian.cloned();
            Box::pin(async move {
                let person = row(party.to_bytes());
                let phones = locked(tx, person, key).await?;
                let Some(phones) = phones else {
                    return Ok::<_, Fault>(());
                };
                if case == Case::BlockedAccess {
                    tx.run::<OpenAccess>((person, "recovery")).await?;
                }
                let phone = row(device.to_bytes());
                tx.run::<RemoveOtherPhones>((person, phone)).await?;
                for old in phones.into_iter().filter(|old| *old != phone) {
                    end_keys(tx, party, old).await?;
                }
                if let Some(new) = enrolment {
                    let bound = (platform.as_deref(), limits.persons);
                    let agreed = guardian.as_ref();
                    trust(tx, (person, phone), (new, agreed), (basis, bound)).await?;
                } else if let Some(guardian) = &guardian {
                    guardian
                        .use_on(tx, "identity.CompleteRecovery", phone)
                        .await?;
                }
                if let Some(session) = session {
                    tx.run::<DropPending>((session,)).await?;
                }
                ended_with(tx, person, limits.cooling).await?;
                if tx.run::<CompleteRecovery>((key, phone)).await? == 0 {
                    return Err(NOT_POSSIBLE);
                }
                tell(tx).await
            })
        })
        .await
    }

    /// The keys of a new phone go to the guard and a new number to `party`. What gets no answer
    /// is repeated by the job.
    pub(crate) async fn after_completion(
        &self,
        ctx: &mut Context,
        found: &Recovery,
    ) -> Result<(), Fault> {
        let party = found.party.ok_or_else(Fault::damaged)?;
        if let Some((device, enrolment)) = waiting_keys(ctx, found.row()).await? {
            let device = DeviceId::from_bytes(*device.as_bytes()).map_err(|_| Fault::damaged())?;
            self.hand_over(ctx, (party, device), &enrolment).await?;
            if waiting_keys(ctx, found.row()).await?.is_some() {
                return Err(unanswered());
            }
        }
        let Some(sealed) = found.new_phone.as_deref() else {
            return Ok(());
        };
        let number = self.secrets.open(found.id.to_bytes(), sealed);
        let number = number.and_then(|bytes| String::from_utf8(bytes).ok());
        let number = PersonalText::new(number.ok_or_else(Fault::damaged)?);
        // A stop that has come since the completion holds the new number too.
        self.may_give(ctx, (Some(party), None), Gives::Named)
            .await?;
        let changed = self
            .outside
            .change_phone(party, &number, &found.id.to_string())
            .await;
        changed.ok_or_else(unanswered)?;
        let key = found.row();
        self.boundaries.step_boundary(Boundary::new(
            "identity.switch",
            "after_completion 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.CompleteRecovery"), |tx| {
            Box::pin(async move {
                tx.run::<ForgetNewPhone>((key,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}

/// Locks in the one order and says which phones there are, or nothing if the recovery is no
/// longer completing.
async fn locked(tx: &mut Tx<'_>, person: RowId, key: RowId) -> Result<Option<Vec<RowId>>, Fault> {
    tx.lock::<LockAccessAlone>(&[person]).await?;
    let phones = tx.all::<CountedPhones>((person,)).await?;
    let phones: Vec<_> = phones.into_iter().map(|(id,)| id).collect();
    tx.lock::<LockDeviceAlone>(&phones).await?;
    let live = tx.all::<LiveSessions>((person,)).await?;
    let live: Vec<_> = live.into_iter().map(|(id,)| id).collect();
    tx.lock::<LockSession>(&live).await?;
    let state = tx.lock::<LockRecovery>(&[key]).await?;
    let ready = matches!(state.first(), Some((state,)) if state == "ready");
    Ok(ready.then_some(phones))
}

async fn end_keys(tx: &mut Tx<'_>, party: PartyId, phone: RowId) -> Result<(), Fault> {
    let device = DeviceId::from_bytes(*phone.as_bytes()).map_err(|_| Fault::damaged())?;
    end_phone_later(tx, party, device).await
}

async fn trust(
    tx: &mut Tx<'_>,
    (person, phone): (RowId, RowId),
    (new, guardian): (&Enrolment, Option<&Agreed>),
    (basis, (platform, persons)): (Vec<String>, (Option<&str>, i32)),
) -> Result<(), Fault> {
    add_phone(tx, person, &new.confirmed, &new.pending).await?;
    if let Some(guardian) = guardian {
        guardian
            .use_on(tx, "identity.CompleteRecovery", phone)
            .await?;
    }
    tx.run::<TrustDevice>((phone, basis)).await?;
    if let Some(platform) = platform {
        let bound = tx.optional::<BindPhone>((phone, platform, persons)).await?;
        if bound != Some((true,)) {
            return Err(Fault::Refused(IdentityError::TooManyPersons));
        }
    }
    Ok(())
}

/// Everything from before ends with the recovery, and the cooling-off starts.
async fn ended_with(tx: &mut Tx<'_>, person: RowId, cooling: i32) -> Result<(), Fault> {
    let live = tx.all::<LiveSessions>((person,)).await?;
    let live: Vec<_> = live.into_iter().map(|(id,)| id).collect();
    tx.run::<EndSessions>((&live, "recovery")).await?;
    tx.run::<CancelOpenApprovals>((person,)).await?;
    tx.run::<EndPayerCodes>((person,)).await?;
    tx.run::<StartRecoveryCooling>((person, cooling)).await?;
    Ok(())
}

async fn waiting_keys(ctx: &mut Context, key: RowId) -> Result<Option<(RowId, Vec<u8>)>, Fault> {
    ctx.read_boxed(|rx| {
        Box::pin(async move {
            let found = rx.optional::<EnrolmentWaiting>((key,)).await;
            found.map_err(Fault::from)
        })
    })
    .await
}

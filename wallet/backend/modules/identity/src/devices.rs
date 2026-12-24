// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The phones of a person as a list and their removal (`IDN-042`).

use kit_class::Personal;
use kit_contract::{Admitted, Call, Caller, Code, Halt, Module, PersonalText, Principal, Token};
use kit_db::{At, Cause, Context, RowId};
use kit_ids::{DeviceId, Instant, PartyId};
use pin::{EndPhoneRequest, PinApi};

use crate::complete::uuid;
use crate::module::{Fault, Outside, SignIn, row, unanswered};
use crate::op;
use crate::queries::{DeviceRow, DeviceView, FindAccess, ListDevices, LockAccess};
use crate::queries::{LockDeviceAlone, RemovePhone, UsableKeys};
use crate::session::{Asking, Need, own_beside};
use crate::tell::tell;
use crate::{IdentityAccess, IdentityAccessState, IdentityActor, IdentityAssurance};
use crate::{IdentityDevice, IdentityDeviceState, IdentityError, IdentityProofKind};
use crate::{ListDevicesRequest, ListDevicesResponse, RemoveDeviceRequest, RemoveDeviceResponse};

/// Who reads or removes: the person itself, or somebody else with the reason to note.
pub(crate) enum By {
    Person(Asking),
    Other(&'static str),
}

impl By {
    fn of(principal: &Principal) -> Result<Self, Fault> {
        match principal.caller() {
            Caller::Customer => Ok(Self::Person(Asking::of(principal)?)),
            Caller::Staff => Ok(Self::Other("staff")),
            _ if principal.calling_module() == Some(Module::Trust) => Ok(Self::Other("risk")),
            _ => Err(Fault::invalid("acting_for")),
        }
    }
}

/// A stored phone as the person sees it. City and country are not known and stay empty.
fn device(found: DeviceRow, current: Option<DeviceId>) -> Result<IdentityDevice, Fault> {
    let (
        id,
        party,
        name,
        model,
        system,
        state,
        reason,
        level,
        basis,
        place,
        registered,
        trusted,
        used,
        removed,
        finger,
        entered,
    ) = found;
    let id = DeviceId::from_bytes(*id.as_bytes()).map_err(|_| Fault::damaged())?;
    let text = |text: Option<String>| -> PersonalText { Personal::new(text.unwrap_or_default()) };
    Ok(IdentityDevice {
        id,
        party_id: PartyId::from_bytes(*party.as_bytes()).map_err(|_| Fault::damaged())?,
        name: text(name),
        model: text(model),
        system: text(system),
        can_confirm: state == "trusted" && entered,
        state: IdentityDeviceState::of(&state).ok_or_else(Fault::damaged)?,
        removed_reason: reason.and_then(|reason| Code::parse(&reason).ok()),
        assurance: level
            .and_then(|level| usize::try_from(level).ok())
            .and_then(|level| IdentityAssurance::ALL.get(level).copied())
            .unwrap_or(IdentityAssurance::Al0),
        trust_basis: basis
            .iter()
            .filter_map(|kind| IdentityProofKind::of(kind))
            .collect(),
        has_approval_key: finger,
        current: current == Some(id),
        last_place: place.map(Personal::new),
        registered_at: registered.0,
        trusted_at: trusted.map(|At(at)| at),
        last_used_at: used.map(|At(at)| at),
        removed_at: removed.map(|At(at)| at),
    })
}

pub(crate) async fn view(
    ctx: &mut Context,
    id: DeviceId,
    current: Option<DeviceId>,
) -> Result<IdentityDevice, Fault> {
    let id = row(id.to_bytes());
    let found = ctx
        .read_boxed(|rx| {
            Box::pin(async move { rx.optional::<DeviceView>((id,)).await.map_err(Fault::from) })
        })
        .await?;
    device(found.ok_or_else(Fault::damaged)?, current)
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// `identity.ListDevices`, newest first. A person sees only the own ones.
    ///
    /// # Errors
    /// `WLT-0001` for a page or person that cannot be asked for, and those of the own session of
    /// a person.
    pub async fn list_devices(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListDevices>,
        request: ListDevicesRequest,
    ) -> Result<ListDevicesResponse, Halt<IdentityError>> {
        let by = By::of(admitted.principal()).map_err(|f| Halt::from(f.refusal()))?;
        let done = self.phones(ctx, &by, &request).await;
        done.map_err(|fault| Halt::from(fault.refusal()))
    }

    async fn phones(
        &self,
        ctx: &mut Context,
        by: &By,
        request: &ListDevicesRequest,
    ) -> Result<ListDevicesResponse, Fault> {
        let size = request.page_size.unwrap_or(20);
        if !(1..=100).contains(&size) {
            return Err(Fault::invalid("page_size"));
        }
        let after = request
            .page_token
            .as_ref()
            .map(|token| DeviceId::parse(token.as_str()).map_err(|_| Fault::invalid("page_token")))
            .transpose()?
            .map(|id| row(id.to_bytes()));
        let (party, current) = match by {
            By::Person(asking) => {
                if request.party_id.is_some_and(|party| party != asking.party) {
                    return Err(Fault::invalid("party_id"));
                }
                let need = (Need::Use, "identity.ListDevices");
                self.standing(ctx, asking, need).await?;
                (asking.party, asking.device)
            }
            By::Other(_) => {
                let party = request.party_id.ok_or(Fault::invalid("party_id"))?;
                (party, None)
            }
        };
        let size = usize::try_from(size).map_err(|_| Fault::damaged())?;
        let (rows, access) = self.read_phones(ctx, party, (after, size)).await?;
        let more = rows.len() > size;
        let devices = rows
            .into_iter()
            .take(size)
            .map(|found| device(found, current))
            .collect::<Result<Vec<_>, _>>()?;
        let next_page_token = devices
            .last()
            .filter(|_| more)
            .map(|last| Token::parse(&last.id.to_string()).map_err(|_| Fault::damaged()))
            .transpose()?;
        Ok(ListDevicesResponse {
            access,
            devices,
            passkeys: Vec::new(),
            next_page_token,
            as_of: self.clock.now(),
        })
    }

    async fn read_phones(
        &self,
        ctx: &mut Context,
        party: PartyId,
        (after, size): (Option<RowId>, usize),
    ) -> Result<(Vec<DeviceRow>, IdentityAccess), Fault> {
        let person = row(party.to_bytes());
        // One more than asked for tells whether there is a next page.
        let limit = i64::try_from(size.saturating_add(1)).map_err(|_| Fault::damaged())?;
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let values = (person, after, limit);
                    rx.all::<ListDevices>(values).await.map_err(Fault::from)
                })
            })
            .await?;
        Ok((rows, self.access_of(ctx, party).await?))
    }

    /// The access of a person as it stands, with the state of the PIN.
    pub(crate) async fn access_of(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<IdentityAccess, Fault> {
        let person = row(party.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    rx.optional::<FindAccess>((person,))
                        .await
                        .map_err(Fault::from)
                })
            })
            .await?;
        let (state, by, reason, read_until, cooling) = found.ok_or(Fault::invalid("party_id"))?;
        let at = |at: Option<At>| -> Option<Instant> { at.map(|At(at)| at) };
        Ok(IdentityAccess {
            party_id: party,
            state: IdentityAccessState::of(&state).ok_or_else(Fault::damaged)?,
            blocked_by: by.and_then(|by| IdentityActor::of(&by)),
            reason_code: reason.and_then(|reason| Code::parse(&reason).ok()),
            read_until: at(read_until),
            cooling_off_until: at(cooling),
            pin_state: self.outside.pin_state(party).await.ok_or_else(unanswered)?,
        })
    }
}

impl<P: PinApi<Store = kit_contract::NoStore>, O: Outside> SignIn<P, O> {
    /// `identity.RemoveDevice`: the phone, its keys, sessions and open sign-ins end in one
    /// change. A person reaches only the own ones; a repeat changes nothing.
    ///
    /// # Errors
    /// `WLT-1370` for a phone that is not one of the person, and those of the own session.
    pub async fn remove_device(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RemoveDevice>,
        request: RemoveDeviceRequest,
    ) -> Result<RemoveDeviceResponse, Halt<IdentityError>> {
        let by = By::of(admitted.principal()).map_err(|f| Halt::from(f.refusal()))?;
        let target = request.device_id;
        let done = async {
            let ended = self.remove(ctx, &by, target).await?;
            if let Some((party, thumbprint)) = ended {
                self.end_at_pin(admitted.deadline(), party, &thumbprint)
                    .await;
            }
            let current = match &by {
                By::Person(asking) => asking.device,
                By::Other(_) => None,
            };
            view(ctx, target, current).await
        };
        let device = done.await.map_err(|fault| match &by {
            By::Person(asking) => fault.halt(asking.session),
            By::Other(_) => Halt::from(fault.refusal()),
        })?;
        Ok(RemoveDeviceResponse { device })
    }

    /// Returns the person and the phone key, which the PIN service also has to forget.
    async fn remove(
        &self,
        ctx: &mut Context,
        by: &By,
        target: DeviceId,
    ) -> Result<Option<(PartyId, String)>, Fault> {
        let phone = row(target.to_bytes());
        let idle = self.idle();
        let (party, keys) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let owner = rx.optional::<crate::queries::FindDevice>((phone,)).await?;
                    Ok::<_, Fault>((owner, rx.all::<UsableKeys>((phone,)).await?))
                })
            })
            .await?;
        let foreign = || Fault::Refused(IdentityError::DeviceNotTrusted);
        let (owner, _) = party.ok_or_else(foreign)?;
        let done = ctx
            .transaction_boxed(Cause::operation("identity.RemoveDevice"), |tx| {
                Box::pin(async move {
                    let reason = match by {
                        By::Person(asking) => {
                            if owner != row(asking.party.to_bytes()) {
                                return Err(foreign());
                            }
                            let need = (Need::Use, idle, &[][..]);
                            if let Err(e) = own_beside(tx, asking, need, Some(phone)).await? {
                                return Ok(Err(e));
                            }
                            "removed"
                        }
                        By::Other(reason) => {
                            tx.lock::<LockAccess>(&[owner]).await?;
                            tx.lock::<LockDeviceAlone>(&[phone]).await?;
                            reason
                        }
                    };
                    let done = tx.run::<RemovePhone>((phone, reason)).await?;
                    tell(tx).await?;
                    Ok::<_, Fault>(Ok(done))
                })
            })
            .await??;
        let party = PartyId::from_bytes(*owner.as_bytes()).map_err(|_| Fault::damaged())?;
        let key = keys.into_iter().find(|(kind, ..)| kind == "phone");
        Ok(key.filter(|_| done > 0).map(|(.., key)| (party, key)))
    }

    /// Without an answer the key stays in the list of ends, which every part watches.
    async fn end_at_pin(&self, deadline: Instant, party_id: PartyId, thumbprint: &str) {
        let operation = "identity.RemoveDevice";
        let Some(caller) = Principal::module(self.trust.cell, Module::Identity, operation) else {
            return;
        };
        let hash = self.secrets.hash("end_phone", &[thumbprint.as_bytes()]);
        let Some(key) = uuid(&hash) else {
            return;
        };
        let call = Call::new(caller, deadline).with_key(key);
        let (Ok(admitted), Ok(phone_key)) = (
            Admitted::<pin::op::EndPhone>::check(&call),
            Token::parse(thumbprint),
        ) else {
            return;
        };
        let request = EndPhoneRequest {
            party_id,
            phone_key,
        };
        let _ = self.pin.end_phone(&mut (), &admitted, request).await;
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events of the sign-in (identity.md §7). The database writes a signal with every change;
//! [`tell`] turns the signals of a transaction into events before it commits, so that a change
//! and its event stand or fall together.

use kit_contract::{Code, Hash};
use kit_db::{At, RowId, Tx};
use kit_ids::{ApprovalId, DeviceId, PartyId, SessionId};

use crate::IdentityWay;
use crate::module::Fault;
use crate::queries::{SignalRow, TakeEndedRecoveries, TakeSignals};
use crate::secrets::hex;
use crate::{
    IdentityAccessBlocked, IdentityAccessUnblocked, IdentityActor, IdentityChannel,
    IdentityPinChanged, IdentityPinWay,
};
use crate::{IdentityCoolingOffCause, IdentityCoolingOffStarted, IdentityDeviceRegistered};
use crate::{IdentityDeviceRemoved, IdentityEvent, IdentityKeyChanged, IdentityKeyKind};
use crate::{
    IdentityPinLocked, IdentitySessionEnd, IdentitySessionEnded, IdentitySignInFailed,
    IdentitySignedIn,
};
use crate::{IdentityRecoveryCase, IdentityRecoveryCompleted, IdentityRecoveryStopped};
use proofs::Word;

kit_events::published!(IdentityEvent: source = "identity", module = crate::Storage, subscribers = []);

/// Writes the events of what this transaction has changed; each signal is told once.
pub(crate) async fn tell(tx: &mut Tx<'_>) -> Result<(), Fault> {
    // Every row is another event with its own number: there is no one statement for them.
    for row in tx.all::<TakeSignals>(()).await? {
        if row.0 == "device_removed" {
            let party = id(Some(row.1), |b| PartyId::from_bytes(b).ok())?;
            let device = id(row.3, |b| DeviceId::from_bytes(b).ok())?;
            crate::jobs::end_phone_later(tx, party, device).await?;
        }
        if let Some((subject, event)) = event(row)? {
            kit_events::write(tx, subject, &event).await?;
        }
    }
    ended_recoveries(tx).await
}

/// The events of the recoveries that this transaction has ended, whatever ended them.
async fn ended_recoveries(tx: &mut Tx<'_>) -> Result<(), Fault> {
    for (approval, person, case, state, reason) in tx.all::<TakeEndedRecoveries>(()).await? {
        // A recovery that never named a person has nobody to tell.
        let Some(person) = person else { continue };
        let approval_id = id(Some(approval), |b| ApprovalId::from_bytes(b).ok())?;
        let party_id = id(Some(person), |b| PartyId::from_bytes(b).ok())?;
        let case = IdentityRecoveryCase::of(&case).ok_or_else(Fault::damaged)?;
        let event = if state == "completed" {
            IdentityEvent::RecoveryCompleted(IdentityRecoveryCompleted {
                approval_id,
                party_id,
                case,
            })
        } else {
            IdentityEvent::RecoveryStopped(IdentityRecoveryStopped {
                approval_id,
                party_id,
                case,
                reason_code: code(reason.as_deref())?,
            })
        };
        kit_events::write(tx, approval_id.to_string(), &event).await?;
    }
    Ok(())
}

fn id<T>(id: Option<RowId>, make: impl Fn([u8; 16]) -> Option<T>) -> Result<T, Fault> {
    id.and_then(|id| make(*id.as_bytes()))
        .ok_or_else(Fault::damaged)
}

fn code(text: Option<&str>) -> Result<Code, Fault> {
    text.and_then(|text| Code::parse(text).ok())
        .ok_or_else(Fault::damaged)
}

/// The event of a signal with its subject; none for what only the watch has to know.
fn event(row: SignalRow) -> Result<Option<(String, IdentityEvent)>, Fault> {
    let (
        kind,
        party,
        session,
        device,
        key,
        first,
        error,
        channel,
        way,
        path,
        ended,
        removed,
        by,
        reason,
        cooling,
    ) = row;
    let party_id = id(Some(party), |b| PartyId::from_bytes(b).ok())?;
    let session_id = || id(session, |b| SessionId::from_bytes(b).ok());
    let device_id = device
        .map(|d| id(Some(d), |b| DeviceId::from_bytes(b).ok()))
        .transpose()?;
    let phone = || device_id.ok_or_else(Fault::damaged);
    let channel = || {
        let channel = channel.as_deref().and_then(IdentityChannel::of);
        channel.ok_or_else(Fault::damaged)
    };
    let way = way.as_deref().and_then(IdentityWay::of);
    let new_device = path.as_deref() == Some("new_device");
    let actor = by.as_deref().and_then(IdentityActor::of);
    let event = match kind.as_str() {
        "signed_in" => IdentityEvent::SignedIn(IdentitySignedIn {
            session_id: session_id()?,
            party_id,
            device_id,
            channel: channel()?,
            way: way.ok_or_else(Fault::damaged)?,
            new_device,
        }),
        "sign_in_failed" => IdentityEvent::SignInFailed(IdentitySignInFailed {
            session_id: session_id()?,
            party_id: Some(party_id),
            device_id,
            channel: channel()?,
            way,
            new_device,
            error_code: code(error.as_deref())?,
        }),
        "session_ended" => IdentityEvent::SessionEnded(IdentitySessionEnded {
            session_id: session_id()?,
            party_id: Some(party_id),
            channel: channel()?,
            reason: ended
                .as_deref()
                .and_then(IdentitySessionEnd::of)
                .ok_or_else(Fault::damaged)?,
        }),
        "new_device" => IdentityEvent::DeviceRegistered(IdentityDeviceRegistered {
            device_id: phone()?,
            party_id,
            first,
        }),
        "device_removed" | "device_blocked" => {
            IdentityEvent::DeviceRemoved(IdentityDeviceRemoved {
                device_id: phone()?,
                party_id,
                reason_code: code(removed.as_deref())?,
            })
        }
        "pin_changed" => IdentityEvent::PinChanged(IdentityPinChanged {
            party_id,
            pin_way: IdentityPinWay::Changed,
            channel: channel()?,
        }),
        // Only the app and USSD take a PIN, and only the app names its phone.
        "pin_locked" => IdentityEvent::PinLocked(IdentityPinLocked {
            party_id,
            channel: device_id.map_or(IdentityChannel::Ussd, |_| IdentityChannel::App),
        }),
        "key_changed" => IdentityEvent::KeyChanged(IdentityKeyChanged {
            thumbprint: thumbprint(key.as_deref())?,
            party_id,
            // A passkey belongs to no phone.
            kind: device_id.map_or(IdentityKeyKind::Passkey, |_| IdentityKeyKind::Approval),
        }),
        other => match access_event(other, party_id, actor, reason.as_deref(), cooling)? {
            Some(event) => event,
            None => return Ok(None),
        },
    };
    let subject = match &event {
        IdentityEvent::SignedIn(_)
        | IdentityEvent::SignInFailed(_)
        | IdentityEvent::SessionEnded(_) => session_id()?.to_string(),
        IdentityEvent::DeviceRegistered(_) | IdentityEvent::DeviceRemoved(_) => {
            phone()?.to_string()
        }
        _ => party_id.to_string(),
    };
    Ok(Some((subject, event)))
}

/// The events that are about the person and not about one phone or session.
fn access_event(
    kind: &str,
    party_id: PartyId,
    actor: Option<IdentityActor>,
    reason: Option<&str>,
    cooling: Option<At>,
) -> Result<Option<IdentityEvent>, Fault> {
    Ok(Some(match kind {
        "access_blocked" => IdentityEvent::AccessBlocked(IdentityAccessBlocked {
            party_id,
            by: actor.ok_or_else(Fault::damaged)?,
            reason_code: code(reason)?,
        }),
        // Only staff lift a block.
        "access_unblocked" => IdentityEvent::AccessUnblocked(IdentityAccessUnblocked {
            party_id,
            by: IdentityActor::Staff,
            reason_code: code(reason)?,
        }),
        "cooling_off_started" => IdentityEvent::CoolingOffStarted(IdentityCoolingOffStarted {
            party_id,
            cause: IdentityCoolingOffCause::NewDevice,
            ends_at: cooling.map(|At(at)| at).ok_or_else(Fault::damaged)?,
        }),
        _ => return Ok(None),
    }))
}

/// The thumbprint as the interface types it: 64 hexadecimal characters.
fn thumbprint(key: Option<&str>) -> Result<Hash, Fault> {
    let key = key.and_then(|key| proofs::Hash::read(key).ok());
    let key = key.ok_or_else(Fault::damaged)?;
    Hash::parse(&hex(key.as_bytes())).map_err(|_| Fault::damaged())
}

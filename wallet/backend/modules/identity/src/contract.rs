// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The errors of the sign-in on the wire: their values, written and read.

use core::time::Duration;

use kit_contract::{ContractError, Fields, Misfit, Object, Reading, Refused, Rule, Value, detail};
use kit_errors::codes::identity::Identity;
use kit_errors::{Code, Registered};

use crate::IdentityError as E;

/// Every error that carries no value.
const PLAIN: [E; 35] = [
    E::SignInFailed,
    E::RefusedByCheck,
    E::PinLocked,
    E::PinTooWeak,
    E::PinUsedBefore,
    E::EnvelopeInvalid,
    E::PinNotSet,
    E::BiometricsChanged,
    E::SmsCodeWrong,
    E::SmsCodeNotAccepted,
    E::FaceCheckFailed,
    E::PasskeyInvalid,
    E::ProofInvalid,
    E::PinEntriesDiffer,
    E::DeviceNotTrusted,
    E::DeviceBlocked,
    E::TooManyPersons,
    E::RequestDenied,
    E::RequestUnanswered,
    E::SessionLocked,
    E::ExternalSignInFailed,
    E::ExternalNotLinked,
    E::ApprovalUsed,
    E::ApprovalExpired,
    E::UnderReview,
    E::PhoneChangeLimit,
    E::PayerCodeInvalid,
    E::PayerCodeMismatch,
    E::WebSignInFailed,
    E::RecoveryNotPossible,
    E::SamePerson,
    E::PersonCodeInvalid,
    E::AccessBlocked,
    E::PinInDialString,
    E::GuardianNeeded,
];

/// A waiting time on the wire: whole seconds, such as `30 s`.
fn waiting(text: &kit_contract::Duration) -> Result<Duration, Misfit> {
    let number = text
        .as_str()
        .strip_suffix(" s")
        .and_then(|n| n.parse().ok());
    number.map(Duration::from_secs).ok_or(Misfit {
        field: "after",
        rule: Rule::Form,
    })
}

fn after(fields: &mut Fields) -> Result<Duration, Misfit> {
    waiting(&fields.take("after")?)
}

/// The error of a code that carries values.
fn valued(name: &str, fields: &mut Fields) -> Result<Option<E>, Misfit> {
    Ok(Some(match name {
        "PIN_WAIT" => E::PinWait {
            after: after(fields)?,
        },
        "PIN_WRONG" => E::PinWrong {
            attempts_left: fields.take("attempts_left")?,
        },
        "PIN_NOT_AVAILABLE" => E::PinNotAvailable {
            after: after(fields)?,
        },
        "DEVICE_LIMIT" => E::DeviceLimit {
            device_ids: fields.take("device_ids")?,
        },
        "MORE_PROOF_NEEDED" => E::MoreProofNeeded {
            kinds: fields.take("kinds")?,
        },
        "SIGNED_OUT" => E::SignedOut {
            reason: fields.take("reason")?,
        },
        "METHOD_NOT_ACCEPTED" => E::MethodNotAccepted {
            methods: fields.take("methods")?,
        },
        "COOLING_OFF" => E::CoolingOff {
            after: after(fields)?,
        },
        "RECOVERY_OPEN" => E::RecoveryOpen {
            recovery_id: fields.take("recovery_id")?,
            state: fields.take("state")?,
        },
        "RECOVERY_WAITING" => {
            let text: Option<kit_contract::Duration> = fields.take("after")?;
            E::RecoveryWaiting {
                after: text.as_ref().map(waiting).transpose()?,
            }
        }
        _ => return Ok(None),
    }))
}

fn wait(object: &mut Object, after: Duration) {
    let text = format!("{} s", after.as_secs());
    object.insert("after".to_owned(), Value::String(text));
}

impl ContractError for E {
    fn codes() -> Vec<Code> {
        Identity::ALL.to_vec()
    }

    fn documented() -> &'static [Code] {
        Identity::ALL
    }

    fn build(code: Code, values: Object) -> Result<Option<Self>, Misfit> {
        if !Identity::ALL.contains(&code) {
            return Ok(None);
        }
        let values = Value::Object(values);
        let fields = &mut Fields::open("IdentityError", values, Reading::REQUEST)?;
        let of_code = |e: &&E| Registered::from(e.registered()).code() == code;
        let error = match PLAIN.iter().find(of_code) {
            Some(plain) => Some(plain.clone()),
            None => valued(code.reason(), fields)?,
        };
        if error.is_some() {
            fields.close()?;
        }
        Ok(error)
    }

    fn below(_: Code, _: Object) -> Result<Option<Refused>, Misfit> {
        Ok(None)
    }

    fn details(&self) -> Object {
        let mut object = Object::new();
        let o = &mut object;
        match self {
            E::PinWait { after }
            | E::PinNotAvailable { after }
            | E::CoolingOff { after }
            | E::RecoveryWaiting { after: Some(after) } => wait(o, *after),
            E::PinWrong { attempts_left } => detail(o, "attempts_left", attempts_left),
            E::DeviceLimit { device_ids } => detail(o, "device_ids", device_ids),
            E::MoreProofNeeded { kinds } => detail(o, "kinds", kinds),
            E::SignedOut { reason } => detail(o, "reason", reason),
            E::MethodNotAccepted { methods } => detail(o, "methods", methods),
            E::RecoveryOpen { recovery_id, state } => {
                detail(o, "recovery_id", recovery_id);
                detail(o, "state", state);
            }
            _ => {}
        }
        object
    }
}

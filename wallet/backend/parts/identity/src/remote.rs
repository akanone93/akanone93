// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The PIN service, the guard and `parties` as programs of their own. Whatever is not a complete
//! answer is no answer: nothing here turns silence into a yes. A call that may have arrived is
//! asked once more with the same content and key.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use identity::KeyEnrolment;
use kit_contract::{
    Admitted, Base64, Declared, Halt, Module, NoStore, PersonalText, Refusal, Store, UuidText,
    Value, Wire,
};
use kit_errors::{GeneralError, RecordId, UnknownCode, Unresolved};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{Instant, PartyId, SystemClock};
use kit_program::ask::intention;
use kit_program::client::{self, Answer, CallFault, Request, Target};
use kit_program::tls::{CertificateSource, Time};
use kit_request::{Home, Part};
use pin::{PinApi, PinError, op};
use serde_json::{Value as Json, json};

/// The longest time of one try.
const TIME: Duration = Duration::from_secs(5);
/// How long a caller waits after a service that did not answer.
const AGAIN: Duration = Duration::from_secs(1);
const PIN_SERVICE: &str = "wallet.v1.PinService";
const GUARD_SERVICE: &str = "wallet.v1.GuardService";
const PARTY_SERVICE: &str = "wallet.v1.PartyService";
const MESSAGE_SERVICE: &str = "wallet.v1.MessageService";
const CONNECTOR_SERVICE: &str = "wallet.v1.ConnectorService";

/// The reason for which a number is opened here: to ask `parties` over the sealed channel.
struct SentToParties;

impl kit_class::Purpose for SentToParties {
    fn name(&self) -> &'static str {
        "identity.parties"
    }
}

/// Where the other programs listen; one without an address is not asked.
#[derive(Clone, Copy, Default)]
pub(crate) struct Addresses {
    pub(crate) pin: Option<SocketAddr>,
    pub(crate) guard: Option<SocketAddr>,
    pub(crate) people: Option<SocketAddr>,
    pub(crate) messages: Option<SocketAddr>,
    pub(crate) connector: Option<SocketAddr>,
}

/// A program of the guard that this one calls with its own certificate.
#[derive(Clone)]
struct Peer {
    source: Arc<dyn CertificateSource>,
    home: Home,
    target: Option<Target>,
    boundaries: Boundaries,
}

impl Peer {
    fn new(
        source: Arc<dyn CertificateSource>,
        home: Home,
        (part, service): (Part, &'static str),
        address: Option<SocketAddr>,
    ) -> Self {
        let target = address.map(|address| Target {
            part,
            address,
            service,
            boundaries: Boundaries::default(),
        });
        Self {
            source,
            home,
            target,
            boundaries: Boundaries::default(),
        }
    }

    /// A call that names no module and purpose.
    async fn send(
        &self,
        operation: &str,
        key: Option<&str>,
        body: &[u8],
    ) -> Result<Answer, CallFault> {
        self.call(operation, None, key, body).await
    }

    /// One call, repeated once with the same content if it is unknown what became of it.
    async fn call(
        &self,
        operation: &str,
        asker: Option<(Module, &'static str)>,
        key: Option<&str>,
        body: &[u8],
    ) -> Result<Answer, CallFault> {
        let target = self.target.as_ref().ok_or(CallFault::NotSent)?;
        let headers: Vec<(&str, &str)> = key.map(|key| ("wallet-key", key)).into_iter().collect();
        let request = Request {
            operation,
            module: asker.map(|asker| asker.0),
            purpose: asker.map_or("", |asker| asker.1),
            body,
            time: TIME,
            headers: &headers,
        };
        let once = || {
            let time: Time = Arc::new(SystemClock);
            client::call(self.source.clone(), self.home, target, request, time)
        };
        match once().await {
            Err(CallFault::Unknown) => once().await.map_err(|_| CallFault::Unknown),
            other => other,
        }
    }
}

/// Why the PIN service gave no answer of the operation.
enum Failed {
    Refused(PinError),
    General(GeneralError),
    Unknown,
}

/// The refusal that the body of an error names; every other body is a stop.
fn refused(body: &[u8]) -> Failed {
    let body = serde_json::from_slice::<serde_json::Value>(body).unwrap_or_default();
    let code = body.get("message").and_then(serde_json::Value::as_str);
    let code = code.and_then(|message| message.split(' ').next());
    let number = |name: &str| body.get(name).and_then(serde_json::Value::as_u64);
    let after = Duration::from_secs(number("retryAfterSeconds").unwrap_or(AGAIN.as_secs()));
    let error = match code {
        Some("WLT-1352") => PinError::Wait { after },
        Some("WLT-1353") => PinError::Locked,
        Some("WLT-1354") => PinError::TooWeak,
        Some("WLT-1355") => PinError::UsedBefore,
        Some("WLT-1356") => PinError::EnvelopeInvalid,
        Some("WLT-1357") => PinError::NotSet,
        Some("WLT-1358") => {
            let left = number("attemptsLeft").and_then(|left| u32::try_from(left).ok());
            let Some(attempts_left) = left else {
                return Failed::General(GeneralError::StoppedForSafety);
            };
            PinError::Wrong { attempts_left }
        }
        Some("WLT-1359") => PinError::NotAvailable { after },
        Some("WLT-1365") => PinError::ProofInvalid,
        Some("WLT-1366") => PinError::EntriesDiffer,
        Some("WLT-1422") => PinError::RecoveryWaiting { after },
        Some("WLT-1432") => PinError::GuardianNeeded,
        Some("WLT-0007") => return Failed::General(GeneralError::KeyReused),
        _ => return Failed::General(GeneralError::StoppedForSafety),
    };
    Failed::Refused(error)
}

/// The answer of status 200 as the operation defines it. After a call that may have changed
/// something, an answer that cannot be read is unknown.
fn read<T: Wire>(answer: &Answer) -> Result<T, Failed> {
    if answer.status != 200 {
        return Err(refused(&answer.body));
    }
    let value: Value = serde_json::from_slice(&answer.body).map_err(|_| Failed::Unknown)?;
    T::accept(value).map_err(|_| Failed::Unknown)
}

/// The content of an enrolment is opened here: to send it to the guard over the sealed channel.
struct SentToGuard;

impl kit_class::Purpose for SentToGuard {
    fn name(&self) -> &'static str {
        "identity.guard"
    }
}

/// `GuardServiceRegisterKeyRequest`.
fn register_body(party: PartyId, enrolment: &KeyEnrolment) -> Json {
    let key = |kind: &str, public: &Base64| json!({ "kind": kind, "publicKey": public.as_str() });
    let mut keys = vec![key("GUARD_KEY_KIND_PHONE", &enrolment.phone_key)];
    let approval = enrolment.approval_key.as_ref();
    keys.extend(approval.map(|public| key("GUARD_KEY_KIND_APPROVAL", public)));
    let method = if enrolment.pin_proof.is_some() {
        "GUARD_CONFIRMATION_METHOD_PIN"
    } else {
        "GUARD_CONFIRMATION_METHOD_SIGNATURE"
    };
    let mut confirmation = json!({
        "method": method,
        "content": enrolment.content.reveal_for(&SentToGuard),
        "shown": enrolment.shown.as_str(),
        "challenge": enrolment.challenge.as_str(),
        "signature": enrolment.signature.as_str(),
        "key": enrolment.key,
        "device": enrolment.device,
    });
    if let (Some(proof), Some(members)) = (&enrolment.pin_proof, confirmation.as_object_mut()) {
        members.insert("pinProof".to_owned(), proof.as_str().into());
    }
    json!({ "partyId": party.to_string(), "keys": keys, "enrolment": confirmation })
}

/// What the answer of `guard.RegisterKey` says.
fn entered(answer: &Answer) -> Option<bool> {
    if answer.status == 200 {
        return Some(true);
    }
    let body: Json = serde_json::from_slice(&answer.body).ok()?;
    let code = body.get("message")?.as_str()?;
    (answer.status == 400 && code.starts_with("WLT-2662 ")).then_some(false)
}

/// The PIN service behind the `PinApi` of `identity`.
pub(crate) struct RemotePin(Peer);

impl RemotePin {
    pub(crate) fn new(
        source: Arc<dyn CertificateSource>,
        home: Home,
        address: Option<SocketAddr>,
    ) -> Self {
        Self(Peer::new(
            source,
            home,
            (Part::Shared("pin"), PIN_SERVICE),
            address,
        ))
    }

    async fn call<O: Declared, T: Wire>(
        &self,
        admitted: &Admitted<O>,
        request: &impl Wire,
    ) -> Result<T, Failed> {
        let body = serde_json::to_vec(&request.write());
        let body = body.map_err(|_| Failed::General(GeneralError::StoppedForSafety))?;
        let key = admitted.key().map(kit_contract::UuidText::as_str);
        self.0.boundaries.step_boundary(Boundary::new(
            "identity.remote",
            "call 1",
            Moment::BeforeSending,
        ));
        match self.0.send(O::OPERATION.name, key, &body).await {
            Ok(answer) => read(&answer),
            Err(CallFault::Unknown) => Err(Failed::Unknown),
            Err(CallFault::NotSent) => {
                Err(Failed::Refused(PinError::NotAvailable { after: AGAIN }))
            }
        }
    }
}

/// For an operation inside the transaction of its caller: an unknown end is a refusal, and the
/// caller repeats it with the same content.
fn refusal(failed: Failed) -> Refusal<PinError> {
    match failed {
        Failed::Refused(error) => Refusal::Module(error),
        Failed::General(error) => error.into(),
        Failed::Unknown => Refusal::Module(PinError::NotAvailable { after: AGAIN }),
    }
}

fn halt(failed: Failed, party: PartyId) -> Halt<PinError> {
    match failed {
        Failed::Refused(error) => Halt::Module(error),
        Failed::General(error) => error.into(),
        Failed::Unknown => match RecordId::parse(&party.to_string()) {
            Some(record) => Unresolved::new(UnknownCode::DEADLINE_EXCEEDED, record).into(),
            None => GeneralError::StoppedForSafety.into(),
        },
    }
}

macro_rules! within {
    ($($method:ident($op:ident, $request:ident) -> $answer:ident;)+) => {$(
        async fn $method(
            &self,
            (): &mut <NoStore as Store>::Transaction<'_>,
            admitted: &Admitted<op::$op>,
            request: pin::$request,
        ) -> Result<pin::$answer, Refusal<PinError>> {
            self.call(admitted, &request).await.map_err(refusal)
        }
    )+};
}

impl PinApi for RemotePin {
    type Store = NoStore;

    within! {
        get_number(GetNumber, GetNumberRequest) -> GetNumberResponse;
        open_recovery(OpenRecovery, OpenRecoveryRequest) -> OpenRecoveryResponse;
        stop_recovery(StopRecovery, StopRecoveryRequest) -> StopRecoveryResponse;
        expect_person(ExpectPerson, ExpectPersonRequest) -> ExpectPersonResponse;
        apply_entries(ApplyEntries, ApplyEntriesRequest) -> ApplyEntriesResponse;
        end_pin(EndPin, EndPinRequest) -> EndPinResponse;
        end_phone(EndPhone, EndPhoneRequest) -> EndPhoneResponse;
    }

    async fn check_pin(
        &self,
        (): &mut <NoStore as Store>::Context,
        admitted: &Admitted<op::CheckPin>,
        request: pin::CheckPinRequest,
    ) -> Result<pin::CheckPinResponse, Halt<PinError>> {
        let done = self.call(admitted, &request).await;
        done.map_err(|failed| halt(failed, request.party_id))
    }

    async fn set_pin(
        &self,
        (): &mut <NoStore as Store>::Context,
        admitted: &Admitted<op::SetPin>,
        request: pin::SetPinRequest,
    ) -> Result<pin::SetPinResponse, Halt<PinError>> {
        let done = self.call(admitted, &request).await;
        done.map_err(|failed| halt(failed, request.party_id))
    }

    async fn get_state(
        &self,
        (): &mut <NoStore as Store>::Context,
        admitted: &Admitted<op::GetState>,
        request: pin::GetStateRequest,
    ) -> Result<pin::GetStateResponse, Refusal<PinError>> {
        self.call(admitted, &request).await.map_err(refusal)
    }
}

/// What `identity` asks of the guard and of `parties`.
pub(crate) struct Peers {
    pin: RemotePin,
    guard: Peer,
    people: Peer,
    messages: Peer,
    connector: Peer,
}

impl Peers {
    pub(crate) fn new(
        source: &Arc<dyn CertificateSource>,
        home: Home,
        addresses: Addresses,
    ) -> Self {
        let guard = (Part::Shared("guard"), GUARD_SERVICE);
        let people = (Part::Shared("people"), PARTY_SERVICE);
        // Without a part of `messages` nothing is sent.
        let part = Part::home(Module::Messages);
        let messages = (part.unwrap_or(Part::Shared("service")), MESSAGE_SERVICE);
        let messages_at = part.and(addresses.messages);
        let part = Part::home(Module::Connectors);
        let connector = (part.unwrap_or(Part::Shared("connector")), CONNECTOR_SERVICE);
        let connector_at = part.and(addresses.connector);
        Self {
            pin: RemotePin::new(source.clone(), home, addresses.pin),
            guard: Peer::new(source.clone(), home, guard, addresses.guard),
            people: Peer::new(source.clone(), home, people, addresses.people),
            messages: Peer::new(source.clone(), home, messages, messages_at),
            connector: Peer::new(source.clone(), home, connector, connector_at),
        }
    }

    /// `message.Send` of a one-time code; a yes only for a complete answer. A refusal and no
    /// answer are the same to the caller: the code may not have left.
    pub(crate) async fn send_code(&self, body: &[u8], key: &UuidText) -> Option<()> {
        self.messages.boundaries.step_boundary(Boundary::new(
            "identity.remote",
            "send_code 1",
            Moment::BeforeSending,
        ));
        let asker = Some((Module::Identity, "identity.SendCode"));
        let call = self.messages.call("Send", asker, Some(key.as_str()), body);
        let answer = call.await.ok().filter(|answer| answer.status == 200)?;
        let value: Value = serde_json::from_slice(&answer.body).ok()?;
        messages::SendResponse::accept(value).ok()?;
        Some(())
    }

    /// `connector.CallDirect` of a reading; the body of an answer of status 200.
    pub(crate) async fn call_direct(&self, body: &[u8], key: &UuidText) -> Option<Vec<u8>> {
        self.connector.boundaries.step_boundary(Boundary::new(
            "identity.remote",
            "call_direct 1",
            Moment::BeforeSending,
        ));
        let asker = Some((Module::Identity, "identity.SendCode"));
        let key = Some(key.as_str());
        let call = self.connector.call("CallDirect", asker, key, body);
        let answer = call.await.ok().filter(|answer| answer.status == 200)?;
        Some(answer.body)
    }

    /// `pin.GetState`.
    pub(crate) async fn pin_state(&self, party: PartyId) -> Option<pin::PinState> {
        let request = pin::GetStateRequest { party_id: party };
        let body = serde_json::to_vec(&request.write()).ok()?;
        self.pin.0.boundaries.step_boundary(Boundary::new(
            "identity.remote",
            "pin_state 1",
            Moment::BeforeSending,
        ));
        let answer = self.pin.0.send("GetState", None, &body).await.ok()?;
        let found: pin::GetStateResponse = read(&answer).ok()?;
        Some(found.state)
    }

    /// `guard.RegisterKey`. Only a named refusal of the enrolment is a no; any other answer
    /// leaves the keys waiting.
    pub(crate) async fn register_key(
        &self,
        party: PartyId,
        enrolment: &KeyEnrolment,
    ) -> Option<bool> {
        let body = register_body(party, enrolment).to_string();
        self.guard.boundaries.step_boundary(Boundary::new(
            "identity.remote",
            "register_key 1",
            Moment::BeforeSending,
        ));
        let answer = self.guard.send("RegisterKey", None, body.as_bytes()).await;
        entered(&answer.ok()?)
    }

    /// `guard.EndKey` of a key of a removed phone; a yes only for a complete answer.
    pub(crate) async fn end_key(&self, thumbprint: &str) -> Option<bool> {
        let body = json!({
            "thumbprint": thumbprint,
            "reason": "GUARD_KEY_END_REASON_DEVICE_REMOVED",
        })
        .to_string();
        self.guard.boundaries.step_boundary(Boundary::new(
            "identity.remote",
            "end_key 1",
            Moment::BeforeSending,
        ));
        let answer = self.guard.send("EndKey", None, body.as_bytes()).await;
        (answer.ok()?.status == 200).then_some(true)
    }

    /// One operation of `parties` for this purpose; the body of a complete yes.
    async fn party(
        &self,
        operation: &str,
        purpose: &'static str,
        key: Option<&str>,
        body: &Json,
    ) -> Option<Json> {
        let asker = Some((Module::Identity, purpose));
        let body = body.to_string();
        let answer = self.people.call(operation, asker, key, body.as_bytes());
        let answer = answer.await.ok().filter(|answer| answer.status == 200)?;
        serde_json::from_slice(&answer.body).ok()
    }

    /// The one active person with this number; nothing for none or for more than one.
    pub(crate) async fn person_of(&self, phone: &PersonalText) -> Option<PartyId> {
        let number = phone.reveal_for(&SentToParties);
        let request = json!({
            "kind": "PARTY_VALUE_KIND_PHONE",
            "value": number,
            "reasonCode": "sign_in",
        });
        let purpose = "identity.StartSignIn";
        let found = self.party("FindByValue", purpose, None, &request).await?;
        let [one] = found.get("matches")?.as_array()?.as_slice() else {
            return None;
        };
        if one.get("state")?.as_str()? != "PARTY_STATE_ACTIVE" {
            return None;
        }
        PartyId::parse(one.get("partyId")?.as_str()?).ok()
    }

    /// The name of a person as `parties` masks it.
    pub(crate) async fn masked_name(&self, party: PartyId) -> Option<PersonalText> {
        let request = json!({ "partyId": party.to_string() });
        let purpose = "identity.GetCodeOwner";
        let found = self.party("GetMasked", purpose, None, &request).await?;
        let name = found.get("party")?.get("displayName")?.as_str()?;
        Some(PersonalText::new(name.to_owned()))
    }

    /// `party.ChangePhone` for a proven number; when it takes effect.
    pub(crate) async fn change_phone(
        &self,
        party: PartyId,
        number: &PersonalText,
        key: &str,
    ) -> Option<Instant> {
        let number = number.reveal_for(&SentToParties);
        let request = json!({ "partyId": party.to_string(), "newNumber": number });
        let key = intention(&["identity.ChangePhone", key])?;
        let purpose = "identity.ChangePhone";
        let done = self.party("ChangePhone", purpose, Some(key.as_str()), &request);
        Instant::parse(done.await?.get("effectiveAt")?.as_str()?).ok()
    }
}

#[cfg(test)]
#[path = "remote_tests.rs"]
mod refusals;

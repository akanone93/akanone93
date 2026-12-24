// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The PIN service behind the `PinApi` of `identity`, and `identity` behind the `PinCheck` of
//! the engine. A call that this build does not translate is refused.

use std::future::ready;
use std::sync::Arc;
use std::time::Duration;

use identity::{IdentityError, Outside, SignIn};
use kit_contract::{Admitted, Base64, Halt, NoStore, Refusal, Refused, Store, Token};
use kit_db::{Database, Work};
use kit_errors::{Failure, GeneralError};
use kit_ids::Instant;
use movement::{PinCheck, SealedPin};
use pin::{
    ApplyEntriesRequest, ApplyEntriesResponse, CheckPinRequest, CheckPinResponse, EndPhoneRequest,
    EndPhoneResponse, EndPinRequest, EndPinResponse, ExpectPersonRequest, ExpectPersonResponse,
    GetNumberRequest, GetNumberResponse, GetStateRequest, GetStateResponse, OpenRecoveryRequest,
    OpenRecoveryResponse, PinApi, PinError, PinMaker, PinProof, PinProofKind, SetPinRequest,
    SetPinResponse, StopRecoveryRequest, StopRecoveryResponse, op,
};
use proofs::Word;
use wallet_pin::{
    CallKey, CheckPin, Entry, GivenProof, Guard, KeyService, Maker, PinService, Source,
};

use crate::{context, text};

const LATER: GeneralError = GeneralError::FeatureDisabled;

/// The `PinApi` of `identity` over the PIN service.
pub struct PinDesk<K, G, S> {
    service: Arc<PinService<K, G, S>>,
}

impl<K, G, S> PinDesk<K, G, S> {
    /// A way to this service.
    #[must_use]
    pub const fn new(service: Arc<PinService<K, G, S>>) -> Self {
        Self { service }
    }
}

fn halt(error: wallet_pin::PinError) -> Halt<PinError> {
    use wallet_pin::PinError as Real;
    let refused = match error {
        Real::Wait { after } => PinError::Wait { after },
        Real::Locked => PinError::Locked,
        Real::TooWeak => PinError::TooWeak,
        Real::UsedBefore => PinError::UsedBefore,
        Real::EnvelopeInvalid => PinError::EnvelopeInvalid,
        Real::NotSet => PinError::NotSet,
        Real::Wrong { attempts_left } => PinError::Wrong { attempts_left },
        Real::NotAvailable(_) => PinError::NotAvailable {
            after: Duration::from_secs(1),
        },
        Real::ProofInvalid => PinError::ProofInvalid,
        Real::EntriesDiffer => PinError::EntriesDiffer,
        Real::RecoveryWaiting { after } => PinError::RecoveryWaiting { after },
        Real::GuardianNeeded => PinError::GuardianNeeded,
        Real::KeyReused => return Halt::Passed(GeneralError::KeyReused.into()),
        Real::ReducedService | Real::Stopped => {
            return Halt::Passed(GeneralError::NotAllowed.into());
        }
    };
    Halt::Module(refused)
}

fn bytes(value: &Base64) -> Option<Vec<u8>> {
    text::decode(value.as_str())
}

fn given(proof: &PinProof) -> Option<GivenProof> {
    match proof.kind {
        PinProofKind::Face => {
            let statement = String::from_utf8(bytes(proof.proof.as_ref()?)?).ok()?;
            Some(GivenProof::Face(statement))
        }
        PinProofKind::Number => Some(GivenProof::Number),
        PinProofKind::Wait => Some(GivenProof::Wait),
        _ => None,
    }
}

/// The request as the service reads it; only an envelope from the app is translated.
fn translated(request: &CheckPinRequest) -> Option<CheckPin> {
    let PinMaker::Phone(phone) = &request.maker else {
        return None;
    };
    let approval = request.approval_id.map(|id| id.to_string());
    let approval = approval.map(|id| proofs::ApprovalId::read(&id)).transpose();
    Some(CheckPin {
        party: proofs::PartyId::read(&request.party_id.to_string()).ok()?,
        purpose: proofs::PinPurpose::read(request.purpose.code()).ok()?,
        entry: Entry {
            maker: Maker::Phone {
                device: proofs::Text::read(&phone.device_id.to_string()).ok()?,
                phone_key: proofs::Hash::read(phone.phone_key.as_str()).ok()?,
            },
            envelope: bytes(&request.envelope.envelope)?,
            content: bytes(&request.envelope.content)?,
            shown: bytes(&request.envelope.shown)?,
        },
        approval: approval.ok()?,
        proofs: request.proofs.iter().map(given).collect::<Option<_>>()?,
    })
}

macro_rules! later {
    ($kind:ident, $store:ty: $($method:ident($request:ty) -> $answer:ty = $op:ident;)+) => {$(
        fn $method(
            &self,
            _: &mut $store,
            _: &Admitted<op::$op>,
            _: $request,
        ) -> impl Future<Output = Result<$answer, $kind<PinError>>> + Send {
            ready(Err($kind::Passed(LATER.into())))
        }
    )+};
}

impl<K: KeyService, G: Guard, S: Source> PinApi for PinDesk<K, G, S> {
    type Store = NoStore;

    async fn check_pin(
        &self,
        (): &mut (),
        admitted: &Admitted<op::CheckPin>,
        request: CheckPinRequest,
    ) -> Result<CheckPinResponse, Halt<PinError>> {
        let invalid = || Halt::Module(PinError::ProofInvalid);
        let key = admitted
            .key()
            .and_then(|key| CallKey::read(&key.to_string()));
        let key = key.ok_or_else(invalid)?;
        let call = translated(&request).ok_or_else(invalid)?;
        let proof = self.service.check_pin(&key, &call).await.map_err(halt)?;
        let pin_proof = Base64::parse(&text::encode(proof.as_bytes())).map_err(|_| invalid())?;
        Ok(CheckPinResponse { pin_proof })
    }

    async fn end_phone(
        &self,
        (): &mut <NoStore as Store>::Transaction<'_>,
        _: &Admitted<op::EndPhone>,
        request: EndPhoneRequest,
    ) -> Result<EndPhoneResponse, Refusal<PinError>> {
        let invalid = || Refusal::Module(PinError::ProofInvalid);
        let party = proofs::PartyId::read(&request.party_id.to_string());
        let key = proofs::Hash::read(request.phone_key.as_str());
        let (Ok(party), Ok(key)) = (party, key) else {
            return Err(invalid());
        };
        let ended = self.service.end_phone(&party, key).await;
        let ended = ended.map_err(|error| match halt(error) {
            Halt::Module(error) => Refusal::Module(error),
            _ => Refusal::Passed(LATER.into()),
        })?;
        let phone_key = Token::parse(&ended.write()).map_err(|_| invalid())?;
        Ok(EndPhoneResponse { phone_key })
    }

    later! {Halt, <NoStore as Store>::Context:
        set_pin(SetPinRequest) -> SetPinResponse = SetPin;
    }

    later! {Refusal, <NoStore as Store>::Transaction<'_>:
        get_number(GetNumberRequest) -> GetNumberResponse = GetNumber;
        open_recovery(OpenRecoveryRequest) -> OpenRecoveryResponse = OpenRecovery;
        stop_recovery(StopRecoveryRequest) -> StopRecoveryResponse = StopRecovery;
        expect_person(ExpectPersonRequest) -> ExpectPersonResponse = ExpectPerson;
        apply_entries(ApplyEntriesRequest) -> ApplyEntriesResponse = ApplyEntries;
        end_pin(EndPinRequest) -> EndPinResponse = EndPin;
    }

    later! {Refusal, <NoStore as Store>::Context:
        get_state(GetStateRequest) -> GetStateResponse = GetState;
    }
}

/// `PinCheck` of the engine: `identity` alone reaches the PIN service.
pub struct SignInPins<P, O> {
    sign_in: Arc<SignIn<P, O>>,
    database: Database,
    deadline: Arc<dyn Fn() -> Instant + Send + Sync>,
}

impl<P, O> SignInPins<P, O> {
    /// Checks through this sign-in over its own database.
    #[must_use]
    pub fn new(
        sign_in: Arc<SignIn<P, O>>,
        database: Database,
        deadline: Arc<dyn Fn() -> Instant + Send + Sync>,
    ) -> Self {
        Self {
            sign_in,
            database,
            deadline,
        }
    }
}

fn refused(halt: Halt<IdentityError>) -> Refused {
    match halt {
        Halt::Module(error) => Refused::of(error),
        Halt::Passed(refused) => refused,
        // The PIN service keeps its answer under the same call: a repeat finds it.
        Halt::Unknown(_) => Failure::internal(std::fmt::Error).into(),
    }
}

impl<P, O> PinCheck for SignInPins<P, O>
where
    P: PinApi<Store = NoStore>,
    O: Outside,
{
    fn check<'a>(&'a self, sealed: SealedPin<'a>) -> Work<'a, (), Refused> {
        Box::pin(async move {
            let ctx = context(&self.database, "identity");
            let mut ctx = ctx.ok_or_else(|| Refused::from(LATER))?;
            let who = (sealed.party, sealed.device, sealed.phone_key);
            let sent = [
                sealed.envelope,
                sealed.content,
                sealed.shown,
                sealed.signature,
            ];
            let checked = self
                .sign_in
                .check_sealed_pin((self.deadline)(), &mut ctx, who, sent);
            checked.await.map_err(refused)
        })
    }
}

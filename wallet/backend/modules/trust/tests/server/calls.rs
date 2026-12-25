// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The requests of the tests, as short calls.

use kit_contract::{Declared, Halted, PersonalText, Refusal, Token};
use kit_db::{Cause, Context};
use kit_errors::GeneralError;
use trust::{
    CreateStopCodeRequest, CreateStopCodeResponse, EndStopCodeRequest, KeepStopRequest,
    LiftEmergencyStopRequest, SetEmergencyStopRequest, SetEmergencyStopResponse, TrustApi,
    TrustError, TrustStop, op,
};

use crate::world::{NUMBER, OWNER, Who, World, halt, halted, key, person, staff};

pub(crate) fn nothing() -> SetEmergencyStopRequest {
    SetEmergencyStopRequest {
        party_id: None,
        reason: None,
        phone_number: None,
        stop_code: None,
        date_of_birth: None,
        document_suffix: None,
    }
}

fn text(text: &str) -> PersonalText {
    PersonalText::new(text.to_owned())
}

pub(crate) fn with_code(number: &str, code: &str) -> SetEmergencyStopRequest {
    SetEmergencyStopRequest {
        phone_number: Some(text(number)),
        stop_code: Some(Token::parse(code).unwrap()),
        ..nothing()
    }
}

pub(crate) fn with_data(born: &str, suffix: &str) -> SetEmergencyStopRequest {
    SetEmergencyStopRequest {
        phone_number: Some(text(NUMBER)),
        date_of_birth: Some(text(born)),
        document_suffix: Some(text(suffix)),
        ..nothing()
    }
}

/// A person without a sign-in on another phone, as a helper asks.
pub(crate) fn stranger() -> Who {
    Who {
        party: None,
        phone: None,
        ..OWNER
    }
}

impl World {
    pub(crate) async fn set_as(
        &self,
        who: Who,
        request: SetEmergencyStopRequest,
    ) -> Result<SetEmergencyStopResponse, String> {
        let admitted = person::<op::SetEmergencyStop>(who, key())?;
        let mut ctx = self.context();
        let done = self.module.set_emergency_stop(&mut ctx, &admitted, request);
        done.await.map_err(halt)
    }

    /// The stop of the owner, confirmed.
    pub(crate) async fn stop(&self) -> TrustStop {
        self.set_as(OWNER, nothing()).await.unwrap().stop.unwrap()
    }

    pub(crate) async fn keep(&self, who: Who, undo: bool) -> Result<TrustStop, String> {
        let admitted = person::<op::KeepStop>(who, key())?;
        let request = KeepStopRequest {
            party_id: None,
            undo,
        };
        let mut ctx = self.context();
        let done = self.module.keep_stop(&mut ctx, &admitted, request).await;
        done.map(|answer| answer.stop).map_err(halt)
    }

    pub(crate) async fn lift(&self, who: Who) -> Result<TrustStop, String> {
        self.lift_with(who, None).await
    }

    pub(crate) async fn lift_with(
        &self,
        who: Who,
        face: Option<&str>,
    ) -> Result<TrustStop, String> {
        let admitted = person::<op::LiftEmergencyStop>(who, key())?;
        let request = LiftEmergencyStopRequest {
            party_id: None,
            face_check_id: face.map(|f| Token::parse(f).unwrap()),
        };
        let mut ctx = self.context();
        let done = self
            .module
            .lift_emergency_stop(&mut ctx, &admitted, request);
        done.await.map(|answer| answer.stop).map_err(halt)
    }

    pub(crate) async fn lift_by_staff(&self, two: bool) -> Result<TrustStop, String> {
        let admitted = staff::<op::LiftEmergencyStop>("wallet.trust.lift", two)?;
        let request = LiftEmergencyStopRequest {
            party_id: Some(crate::world::party(crate::world::PERSON)),
            face_check_id: None,
        };
        let mut ctx = self.context();
        let done = self
            .module
            .lift_emergency_stop(&mut ctx, &admitted, request);
        done.await.map(|answer| answer.stop).map_err(halt)
    }

    pub(crate) async fn new_code(&self, who: Who) -> Result<String, String> {
        let admitted = person::<op::CreateStopCode>(who, key())?;
        let answer = self.code_answer(&admitted).await?;
        Ok(answer.stop_code.unwrap().as_str().to_owned())
    }

    pub(crate) async fn code_answer(
        &self,
        admitted: &kit_contract::Admitted<op::CreateStopCode>,
    ) -> Result<CreateStopCodeResponse, String> {
        let request = CreateStopCodeRequest { language: None };
        let mut ctx = self.context();
        let done = self.module.create_stop_code(&mut ctx, admitted, request);
        done.await.map_err(halt)
    }

    pub(crate) async fn end_code(&self, who: Who) -> Result<(), String> {
        let admitted = person::<op::EndStopCode>(who, key())?;
        let request = EndStopCodeRequest { lost: false };
        let mut ctx = self.context();
        let done = self.module.end_stop_code(&mut ctx, &admitted, request);
        done.await.map(|_| ()).map_err(halt)
    }

    pub(crate) async fn resume(&self) -> usize {
        let mut ctx = self.context();
        self.module.resume(&mut ctx).await.unwrap()
    }
}

/// A change in the caller's transaction, as the request layer runs it.
pub(crate) async fn put_off(
    world: &World,
    who: Who,
    point: trust::TrustPointCode,
) -> Result<(), String> {
    let admitted = person::<op::PutOffPoint>(who, key())?;
    let request = trust::PutOffPointRequest { point };
    let mut ctx: Context = world.context();
    let name = <op::PutOffPoint as Declared>::OPERATION.full_name;
    let api = &world.module;
    ctx.transaction_boxed(Cause::operation(name), |tx| {
        let (admitted, request) = (&admitted, request.clone());
        Box::pin(async move {
            api.put_off_point(tx, admitted, request)
                .await
                .map(|_| ())
                .map_err(Stop::from)
        })
    })
    .await
    .map_err(|stop| halted(Halted::from(stop.refusal().pass())))
}

/// A refusal inside a transaction of a test, which takes the transaction back.
pub(crate) enum Stop {
    Refused(Refusal<TrustError>),
    Database,
}

impl Stop {
    pub(crate) fn refusal(self) -> Refusal<TrustError> {
        match self {
            Self::Refused(refusal) => refusal,
            Self::Database => Refusal::from(GeneralError::ChangedMeanwhile),
        }
    }
}

impl From<Refusal<TrustError>> for Stop {
    fn from(refusal: Refusal<TrustError>) -> Self {
        Self::Refused(refusal)
    }
}

impl From<kit_db::DbError> for Stop {
    fn from(_: kit_db::DbError) -> Self {
        Self::Database
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Calls of members of the staff, run in a transaction that is rolled back where the call is
//! refused.

use kit_contract::testing::{Ask, OTHER_STAFF, STAFF};
use kit_contract::{Admitted, Approval, Caller, Declared, Refusal, UuidText, Value, Wire};
use risk::RiskError;

/// The member of staff who signs a call.
pub(crate) const ANNA: &str = STAFF;
/// The one who co-signs.
pub(crate) const BORIS: &str = "stf_01jv000000e00800000000000k";
/// Another one who signs alone.
pub(crate) const CARA: &str = OTHER_STAFF;

pub(crate) enum Stop {
    Database(kit_db::DbError),
    Refused(Refusal<RiskError>),
}

impl From<kit_db::DbError> for Stop {
    fn from(error: kit_db::DbError) -> Self {
        Self::Database(error)
    }
}

/// An admitted call of [`ANNA`] or [`CARA`], co-signed by [`BORIS`] where one is named.
pub(crate) fn by<O: Declared>(who: &str, second: Option<&str>, key: u32) -> Admitted<O> {
    let mut ask = Ask::new(O::OPERATION, Caller::Staff).unwrap();
    if who == CARA {
        ask = ask.another();
    }
    if second.is_some() {
        assert_eq!(
            second,
            Some(BORIS),
            "only one co-signer is known to the samples"
        );
        ask = ask.showing(&[Approval::FourEyes, Approval::Reason]);
    }
    let key = UuidText::parse(&format!("00000000-0000-4000-9000-{key:012}")).unwrap();
    Admitted::check(&ask.call().unwrap().with_key(key)).unwrap()
}

pub(crate) fn request<O: Declared>(body: Value) -> O::Request {
    O::Request::accept(body).unwrap()
}

/// Runs a changing operation as the request layer does: nothing stays of a refusal.
macro_rules! run {
    ($world:expr, $method:ident, $call:expr, $request:expr) => {{
        let mut ctx = $world.context();
        let (module, call, request) = (&$world.module, &$call, &$request);
        let done = ctx
            .transaction_boxed(kit_db::Cause::operation("risk.Test"), |tx| {
                Box::pin(async move {
                    let done = module.$method(tx, call, request.clone()).await;
                    done.map_err(crate::staff::Stop::Refused)
                })
            })
            .await;
        match done {
            Ok(answer) => Ok(answer),
            Err(crate::staff::Stop::Refused(refusal)) => Err(refusal),
            Err(crate::staff::Stop::Database(error)) => panic!("{error:?}"),
        }
    }};
}
pub(crate) use run;

/// The word of the error with which a call was refused.
pub(crate) fn code<T>(found: Result<T, Refusal<RiskError>>) -> String {
    match found {
        Ok(_) => "done".to_owned(),
        Err(refusal) => format!("{refusal:?}"),
    }
}

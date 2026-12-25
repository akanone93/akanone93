// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The registers of a part over its database (`ARC-087`, `IDN-054`): its copy of the keys and
//! of the sessions that have ended. What the copy does not tell is refused.

use std::sync::{Mutex, PoisonError};

use kit_db::{Context, Migration, Owner, RowId};
use kit_ids::{Instant, SessionId};
use proofs::{Hash, Keys};

use crate::pass::{Checker, PassFault, Received, Registers, SessionState, Setup};
use crate::passed::Passed;

/// The tables of the copy in every module. It comes after the migrations of the kit.
pub const COPIES_MIGRATION: Migration = Migration::new(
    8,
    "0008_copies",
    include_str!("../migrations/0008_copies.sql"),
);

kit_db::shared_queries! {
    list = copy_checks;
    /// Reads the copy for one pass.
    read FindCopy = "queries/find_copy.sql": (RowId, &'a [u8]) -> (bool, Option<Vec<u8>>);
}

/// Notes what a token asks for. It decides nothing: with no key, no pass passes it.
#[derive(Default)]
struct Asked(Mutex<(Option<SessionId>, Option<Hash>)>);

impl Registers for Asked {
    fn session(&self, id: SessionId) -> SessionState {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).0 = Some(id);
        SessionState::Live
    }

    fn key(&self, thumbprint: &Hash) -> Option<Vec<u8>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).1 = Some(*thumbprint);
        None
    }

    fn platform_covers(&self, _: &str, _: &str, _: &[u8]) -> bool {
        false
    }
}

/// What the copy says about one session and one key.
struct Copy {
    session: SessionId,
    state: SessionState,
    thumbprint: Hash,
    public: Option<Vec<u8>>,
}

impl Registers for Copy {
    fn session(&self, id: SessionId) -> SessionState {
        if id == self.session {
            self.state
        } else {
            SessionState::Unknown
        }
    }

    fn key(&self, thumbprint: &Hash) -> Option<Vec<u8>> {
        let asked = *thumbprint == self.thumbprint;
        self.public.clone().filter(|_| asked)
    }

    // No part holds the key of the platform yet: USSD is refused.
    fn platform_covers(&self, _: &str, _: &str, _: &[u8]) -> bool {
        false
    }
}

/// Checks a pass with the copy of this module, as [`Checker::check`] does. The database is
/// asked only for a token whose signature and times have passed.
///
/// # Errors
/// The first check that was not passed; `Session` without a copy that is complete.
pub async fn check_with_copies<M: Owner>(
    setup: &Setup,
    keys: &Keys,
    context: &mut Context,
    _: M,
    received: &Received<'_>,
    now: Instant,
) -> Result<Passed, PassFault> {
    let asked = Asked::default();
    let probe = Checker {
        setup,
        keys,
        registers: &asked,
    };
    let first = probe.check(received, now).err();
    let found = *asked.0.lock().unwrap_or_else(PoisonError::into_inner);
    let (Some(session), Some(thumbprint)) = found else {
        return Err(first.unwrap_or(PassFault::Session));
    };
    let row = RowId::new(session.to_bytes());
    let copy = context
        .read_boxed(move |rx| {
            Box::pin(async move {
                let values = (row, thumbprint.as_bytes().as_slice());
                rx.optional::<FindCopy<M>>(values).await
            })
        })
        .await
        .map_err(|_| PassFault::Session)?;
    let (ended, public) = copy.ok_or(PassFault::Session)?;
    let registers = Copy {
        session,
        state: if ended {
            SessionState::Ended
        } else {
            SessionState::Live
        },
        thumbprint,
        public,
    };
    let checker = Checker {
        setup,
        keys,
        registers: &registers,
    };
    checker.check(received, now)
}

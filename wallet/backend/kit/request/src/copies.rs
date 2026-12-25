// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The registers of a part over its database (`ARC-087`, `IDN-054`): its copy of the keys of
//! tokens and of what has ended. No part keeps the keys of persons: the pass shows its key, and
//! the signed token names its thumbprint. What the copy cannot tell is refused.

use std::sync::{Mutex, PoisonError};

use kit_contract::Caller;
use kit_db::{Context, Migration, Owner, RowId};
use kit_ids::{Instant, SessionId};
use proofs::{Algorithm, Hash, Key, Keys, Session, StaffSession, Word as _};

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
    read FindCopy = "queries/find_copy.sql": (RowId, &'a [u8]) -> (bool, bool, bool, bool);
    /// The keys of tokens.
    read FindTokens = "queries/find_tokens.sql": () -> (String, String, Option<Vec<u8>>, bool);
    /// Whether a person has been ended.
    read PersonEnded = "queries/person_ended.sql": (RowId) -> (bool);
}

/// One key of tokens as the copy holds it.
type TokenKey = (String, String, Option<Vec<u8>>, bool);

/// The keys of tokens: those of the lists, as soon as a list has told any, so that a key that an
/// owner has ended does not count from the installation either; those of the installation
/// before. Nothing if a key of the lists cannot be read.
fn token_keys(setup: &Setup, installed: &Keys, told: &[TokenKey]) -> Option<Keys> {
    if told.is_empty() {
        return Some(installed.clone());
    }
    let cell = proofs::CellId::read(&setup.home.cell.to_string()).ok()?;
    let env = setup.home.env;
    let live = told.iter().filter(|(.., ended)| !ended);
    let keys = live.map(|(owner, name, public, _)| {
        let name = proofs::Text::read(name).ok()?;
        let public = public.as_deref()?;
        let issuer = |text: &str| proofs::Text::read(text).ok();
        let algorithm = Algorithm::Es256;
        if owner == "identity" {
            let issuer = issuer(&setup.identity_issuer)?;
            Key::new::<Session>(name, algorithm, issuer, cell.clone(), env, public).ok()
        } else {
            let issuer = issuer(&setup.staff_issuer)?;
            Key::new::<StaffSession>(name, algorithm, issuer, cell.clone(), env, public).ok()
        }
    });
    Keys::new(keys.collect::<Option<Vec<_>>>()?).ok()
}

/// Notes what a token asks for. It decides nothing: with no key, no pass passes it.
#[derive(Default)]
struct Asked(Mutex<(Option<SessionId>, Option<Hash>)>);

impl Registers for Asked {
    fn session(&self, id: SessionId) -> SessionState {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).0 = Some(id);
        SessionState::Live
    }

    fn key_ended(&self, thumbprint: &Hash) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).1 = Some(*thumbprint);
        true
    }

    fn platform_covers(&self, _: &str, _: &str, _: &[u8]) -> bool {
        false
    }
}

/// What the copy says about one session and one key.
struct Copy {
    session: Option<SessionId>,
    state: SessionState,
    thumbprint: Hash,
    ended: bool,
}

impl Registers for Copy {
    fn session(&self, id: SessionId) -> SessionState {
        if Some(id) == self.session {
            self.state
        } else {
            SessionState::Unknown
        }
    }

    fn key_ended(&self, thumbprint: &Hash) -> bool {
        *thumbprint != self.thumbprint || self.ended
    }

    // No part holds the key of the platform yet: USSD is refused.
    fn platform_covers(&self, _: &str, _: &str, _: &[u8]) -> bool {
        false
    }
}

/// Checks a pass with the copy of this module, as [`Checker::check`] does. The database is
/// asked for the keys of tokens, and for session and key only once signature and times of the
/// token have passed. `installed` are the keys of tokens that came with the installation.
///
/// # Errors
/// The first check that was not passed; `Session` without a list of the owner that is at most
/// 5 s old, for an ended session, key or person.
pub async fn check_with_copies<M: Owner>(
    setup: &Setup,
    installed: &Keys,
    context: &mut Context,
    _: M,
    received: &Received<'_>,
    now: Instant,
) -> Result<Passed, PassFault> {
    let unread = |_| PassFault::Session;
    let told = context
        .read_boxed(|rx| Box::pin(async move { rx.all::<FindTokens<M>>(()).await }))
        .await
        .map_err(unread)?;
    let keys = token_keys(setup, installed, &told).ok_or(PassFault::Token)?;
    let asked = Asked::default();
    let probe = Checker {
        setup,
        keys: &keys,
        registers: &asked,
    };
    let first = probe.check(received, now).err();
    let found = *asked.0.lock().unwrap_or_else(PoisonError::into_inner);
    // A pass without a token asks for no session.
    let (session, Some(thumbprint)) = found else {
        return Err(first.unwrap_or(PassFault::Session));
    };
    let row = RowId::new(session.map_or([0; 16], SessionId::to_bytes));
    let copy = context
        .read_boxed(move |rx| {
            Box::pin(async move {
                let values = (row, thumbprint.as_bytes().as_slice());
                rx.optional::<FindCopy<M>>(values).await
            })
        })
        .await
        .map_err(unread)?;
    let (session_ended, key_ended, persons_told, staff_told) = copy.ok_or(PassFault::Session)?;
    let registers = Copy {
        session,
        state: match (session_ended, persons_told || staff_told) {
            (true, _) => SessionState::Ended,
            (false, true) => SessionState::Live,
            (false, false) => SessionState::Unknown,
        },
        thumbprint,
        ended: key_ended,
    };
    let checker = Checker {
        setup,
        keys: &keys,
        registers: &registers,
    };
    let passed = checker.check(received, now)?;
    // The list of the owner of the token is the one that has to be fresh.
    if passed.role() == Caller::Staff {
        return staff_told.then_some(passed).ok_or(PassFault::Session);
    }
    if !persons_told {
        return Err(PassFault::Session);
    }
    let Some(party) = passed.party() else {
        return Ok(passed);
    };
    let party = RowId::new(party.to_bytes());
    let gone = context
        .read_boxed(move |rx| {
            Box::pin(async move { rx.optional::<PersonEnded<M>>((party,)).await })
        })
        .await
        .map_err(unread)?;
    match gone {
        Some((false,)) => Ok(passed),
        _ => Err(PassFault::Session),
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `Ends`: the stream of `identity.WatchEnded`. An entry that does not name exactly what its
//! kind says is no answer, so the movement waits.

use std::sync::Arc;

use identity::{IdentityEnded, IdentityEndedKind, SignIn, WatchEndedRequest, op};
use kit_contract::{Admitted, Call, Hash, Module, Principal, Token};
use kit_db::{Database, Work};
use kit_ids::{CellId, Instant};
use movement::{EndedNote, Ends, EndsPage, Gone, NoAnswer};
use pin::PinApi;
use proofs::Word;

use crate::context;

/// The entries that one answer of `identity.WatchEnded` holds at most.
const PAGE: usize = 1000;

/// The ends that `identity` tells.
pub struct SignInEnds<P, O> {
    sign_in: Arc<SignIn<P, O>>,
    database: Database,
    cell: CellId,
    deadline: Arc<dyn Fn() -> Instant + Send + Sync>,
}

impl<P, O> SignInEnds<P, O> {
    /// Reads through this sign-in over its own database.
    #[must_use]
    pub fn new(
        sign_in: Arc<SignIn<P, O>>,
        database: Database,
        cell: CellId,
        deadline: Arc<dyn Fn() -> Instant + Send + Sync>,
    ) -> Self {
        Self {
            sign_in,
            database,
            cell,
            deadline,
        }
    }
}

fn key_of(text: &Token) -> Option<Hash> {
    let read = proofs::Hash::read(text.as_str()).ok()?;
    Hash::parse(&crate::text::hex(read.as_bytes())).ok()
}

fn note(one: IdentityEnded) -> Option<EndedNote> {
    let named = (one.session_id, one.party_id, one.key);
    let gone = match (one.kind, named) {
        (IdentityEndedKind::Session, (Some(session), None, None)) => Gone::Session(session),
        (IdentityEndedKind::Person, (None, Some(party), None)) => Gone::Person(party),
        (IdentityEndedKind::Key, (None, None, Some(key))) => Gone::Key(key_of(&key)?),
        _ => return None,
    };
    Some(EndedNote {
        gone,
        at: one.ended_at,
    })
}

impl<P, O> SignInEnds<P, O>
where
    P: PinApi + Send + Sync,
    O: identity::Outside,
{
    async fn read(&self, after: Option<&str>) -> Option<EndsPage> {
        let purpose = Module::Movement.purposes().first()?;
        let principal = Principal::module(self.cell, Module::Movement, purpose)?;
        let call = Call::new(principal, (self.deadline)());
        let admitted: Admitted<op::WatchEnded> = Admitted::check(&call).ok()?;
        let request = WatchEndedRequest {
            lists_from: None,
            after: after.map(Token::parse).transpose().ok()?,
        };
        let mut ctx = context(&self.database, "identity")?;
        let answer = self.sign_in.watch_ended(&mut ctx, &admitted, request);
        let answer = answer.await.ok()?;
        let position = answer.position.as_str().to_owned();
        let moved = after != Some(position.as_str());
        // A full page that does not move on would leave entries unread.
        if !moved && answer.ended.len() >= PAGE {
            return None;
        }
        let more = moved && !answer.ended.is_empty();
        let ended = answer.ended.into_iter().map(note).collect::<Option<_>>()?;
        Some(EndsPage {
            ended,
            position,
            more,
        })
    }
}

impl<P, O> Ends for SignInEnds<P, O>
where
    P: PinApi + Send + Sync,
    O: identity::Outside,
{
    fn since<'a>(&'a self, after: Option<&'a str>) -> Work<'a, EndsPage, NoAnswer> {
        Box::pin(async move { self.read(after).await.ok_or(NoAnswer) })
    }
}

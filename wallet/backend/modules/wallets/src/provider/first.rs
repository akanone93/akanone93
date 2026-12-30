// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The first part of a change: what a caller must lock and confirm before any lock of a wallet
//! or of the ledger, for example the counters of limits. The order of locks is movement,
//! pricing, wallet, ledger (`ARC-023`); `commit_with` runs after the booking and is too late
//! for this.
//!
//! In `native` mode the first part runs in the transaction of the change, after the key is
//! claimed. A provider for the wallet system of a bank runs it in the transaction that records
//! the step before the call outside.
//!
//! `commit_with` stays the last part and must not refuse: whatever can be refused belongs here.

use core::future::{Future, ready};

use kit_contract::{Admitted, CommitWith, Halt, Refused, Store};
use kit_db::{DbError, Digest, ProofClass};
use kit_errors::GeneralError;

use super::{
    CaptureHoldRequest, PlaceHoldRequest, PlaceHoldResponse, PostRequest, ProviderPosting,
    ReleaseHoldRequest, ReleaseHoldResponse, ReverseRequest, WalletProvider, op,
};
use crate::WalletError;

/// Why the first part does not let the change go on.
#[derive(Debug)]
pub enum FirstStop {
    /// Refused for good under this key. The bytes are all that [`FirstPart::refusal`] needs to
    /// say it again: codes, IDs and amounts, never personal data; at most 60 KiB.
    Refused(Vec<u8>),
    /// The database. Nothing is stored and the request may be sent again.
    Database(DbError),
}

impl From<DbError> for FirstStop {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

/// The first part of a change of a provider, for the request `R`. `()` does nothing.
pub trait FirstPart<S: Store, R>: Send + Sync {
    /// The class and the hash of the proof on which the change rests. They stand in the cause of
    /// the transaction that carries it out, so the history of the booking names them
    /// (`MOV-110`). Read before the transaction is opened; nothing by default.
    fn proof(&self) -> Option<(ProofClass, Digest)> {
        None
    }

    /// Locks and confirms. A refusal takes back all of it, and nothing is booked. It runs
    /// once for each key, unless the change fails later: then it is taken back and runs again.
    ///
    /// # Errors
    /// [`FirstStop`].
    fn run(
        &self,
        tx: &mut S::Transaction<'_>,
        request: &R,
    ) -> impl Future<Output = Result<(), FirstStop>> + Send;

    /// The refusal for the bytes of [`FirstStop::Refused`], the same at every call.
    fn refusal(&self, kept: &[u8]) -> Refused;
}

impl<S: Store, R: Sync> FirstPart<S, R> for () {
    fn run(
        &self,
        _: &mut S::Transaction<'_>,
        _: &R,
    ) -> impl Future<Output = Result<(), FirstStop>> + Send {
        ready(Ok(()))
    }

    fn refusal(&self, _: &[u8]) -> Refused {
        GeneralError::NotAllowed.into()
    }
}

/// Declares the changes with a first part, one method for each.
macro_rules! with_first {
    ($($(#[$doc:meta])* $method:ident($operation:ident, $request:ty) -> $answer:ty;)+) => {
        /// The changes of a [`WalletProvider`] with a first part. A caller that needs none
        /// uses the plain operation.
        pub trait FirstThenBook: WalletProvider {$(
            $(#[$doc])*
            fn $method<F, W>(
                &self,
                ctx: &mut <Self::Store as Store>::Context,
                admitted: &Admitted<op::$operation>,
                request: $request,
                first: &F,
                with: &W,
            ) -> impl Future<Output = Result<$answer, Halt<WalletError>>> + Send
            where
                F: FirstPart<Self::Store, $request>,
                W: CommitWith<Self::Store, $answer>;
        )+}
    };
}

with_first! {
    /// `PlaceHold` after a first part.
    place_hold_after(PlaceHold, PlaceHoldRequest) -> PlaceHoldResponse;
    /// `CaptureHold` after a first part.
    capture_hold_after(CaptureHold, CaptureHoldRequest) -> ProviderPosting;
    /// `ReleaseHold` after a first part.
    release_hold_after(ReleaseHold, ReleaseHoldRequest) -> ReleaseHoldResponse;
    /// `Post` after a first part.
    post_after(Post, PostRequest) -> ProviderPosting;
    /// `Reverse` after a first part.
    reverse_after(Reverse, ReverseRequest) -> ProviderPosting;
}

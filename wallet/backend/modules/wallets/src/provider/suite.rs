// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The checks that every implementation of [`WalletProvider`] passes: the fake, the native mode
//! and the connected mode (`VER-111`).

use core::future::{Future, ready};
use core::sync::atomic::{AtomicUsize, Ordering};

use kit_contract::suite::{Bench, request, run as run_all};
use kit_contract::testing::admitted;
use kit_contract::{Caller, CommitWith, Store};
use kit_errors::codes::wallets::Wallets;
use kit_errors::{Code, Failure, GeneralError};

use super::{CASES, OPERATIONS, WalletProvider, op};
use crate::WalletError;

/// The codes of the wallets that a change of a balance or a hold gives.
pub(crate) const OWN: &[Wallets] = &[
    Wallets::WALLET_RESTRICTED,
    Wallets::WALLET_DORMANT,
    Wallets::WALLET_PENDING,
    Wallets::MINIMUM_BALANCE,
    Wallets::OPENING_REFUSED,
    Wallets::HOLDER_APPROVAL_MISSING,
    Wallets::HOLD_NOT_PROVEN,
];

/// Runs all checks and returns what was found; an empty list is a pass. The changes of the
/// caller are checked by [`commits`].
pub async fn run(bench: &impl Bench) -> Vec<String> {
    let own: Vec<Code> = OWN.iter().map(|code| code.code()).collect();
    let others = Wallets::ALL.iter().filter(|code| !own.contains(code));
    let others: Vec<Code> = others.copied().collect();
    run_all::<_, WalletError>(bench, OPERATIONS, CASES, &others).await
}

/// Counts how often the changes of a caller became final.
#[derive(Default)]
struct Count(AtomicUsize);

impl Count {
    fn get(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

impl<S: Store, A> CommitWith<S, A> for Count {
    fn commit(
        &self,
        _: &mut S::Transaction<'_>,
        _: &A,
    ) -> impl Future<Output = Result<(), Failure>> + Send {
        self.0.fetch_add(1, Ordering::SeqCst);
        ready(Ok(()))
    }
}

/// Changes of a caller that cannot be made.
struct Failing;

impl<S: Store, A> CommitWith<S, A> for Failing {
    fn commit(
        &self,
        _: &mut S::Transaction<'_>,
        _: &A,
    ) -> impl Future<Output = Result<(), Failure>> + Send {
        ready(Err(GeneralError::NotAllowed.into()))
    }
}

/// Checks the changes of the caller (`commit_with`): they become final once with the first
/// answer, not with a repeat and not with a refusal, and an answer without them does not stand.
/// The provider is in the ordinary situation of the samples.
pub async fn commits<P: WalletProvider>(
    provider: &P,
    ctx: &mut <P::Store as Store>::Context,
) -> Vec<String> {
    let mut findings = Vec::new();
    let mut check = |holds: bool, finding: &str| {
        if !holds {
            findings.push(finding.to_owned());
        }
    };
    let post = admitted::<op::Post>(Caller::System);
    let hold = admitted::<op::PlaceHold>(Caller::System);
    let reverse = admitted::<op::Reverse>(Caller::System);
    let (Some(post), Some(hold), Some(reverse)) = (post, hold, reverse) else {
        return vec!["no call can be built".to_owned()];
    };
    let transfer = request::<op::Post>(CASES, "a transfer is posted");
    let amount = request::<op::PlaceHold>(CASES, "an amount is held");
    let twice = request::<op::Reverse>(CASES, "a posting is reversed a second time");
    let (Some(transfer), Some(amount), Some(twice)) = (transfer, amount, twice) else {
        return vec!["a sample is missing".to_owned()];
    };
    let count = Count::default();
    let first = provider.post(ctx, &post, transfer.clone(), &count).await;
    check(
        first.is_ok() && count.get() == 1,
        "the changes of the caller do not become final once with the answer",
    );
    let repeat = provider.post(ctx, &post, transfer, &count).await;
    check(
        repeat.is_ok() && count.get() == 1,
        "a repeat makes the changes of the caller again",
    );
    let refused = provider.reverse(ctx, &reverse, twice, &count).await;
    check(
        refused.is_err() && count.get() == 1,
        "a refusal makes the changes of the caller",
    );
    let undone = provider
        .place_hold(ctx, &hold, amount.clone(), &Failing)
        .await;
    check(
        undone.is_err(),
        "an answer is given although the changes of the caller have failed",
    );
    let again = provider.place_hold(ctx, &hold, amount, &count).await;
    check(
        again.is_ok() && count.get() == 2,
        "after a failure the same key does not bring answer and changes",
    );
    findings
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The wallets as provider of balances: repeats and refusals.

use core::future::{Future, ready};
use core::pin::pin;
use core::sync::atomic::{AtomicUsize, Ordering};

use ledger::LedgerSide;
use tokio::sync::Notify;

use kit_contract::{
    Admitted, Approved, Call, CommitWith, DbStore, Declared, Halt, Hash, KeptApproval, Module,
    Principal, Store, Strength, UuidText,
};
use kit_errors::Failure;
use kit_ids::{ApprovalId, BusinessDate, CellId, Instant, PartyId, WalletId};
use wallets::provider::{
    GetPostingRequest, PlaceHoldRequest, PlaceHoldResponse, PostRequest, ProviderEntriesRequest,
    ProviderHoldFor, ProviderLine, ProviderPlace, ProviderPosting, ProviderResult, ReverseRequest,
    WalletProvider, op,
};
use wallets::{
    NativeProvider, Proposed, Restriction, WalletEntrySide, WalletHoldReason, WalletHolderRight,
    WalletRestrictionSide, WalletRestrictionSource, WalletSigning,
};

use crate::world::{World, code, key, money};

/// Counts how often the changes of the caller were asked for.
#[derive(Default)]
struct Count(AtomicUsize);

impl CommitWith<DbStore, PlaceHoldResponse> for Count {
    fn commit(
        &self,
        _: &mut <DbStore as Store>::Transaction<'_>,
        _: &PlaceHoldResponse,
    ) -> impl Future<Output = Result<(), Failure>> + Send {
        self.0.fetch_add(1, Ordering::SeqCst);
        ready(Ok(()))
    }
}

fn hold(world: &World, wallet: WalletId, units: i64, approved: &[PartyId]) -> PlaceHoldRequest {
    PlaceHoldRequest {
        wallet_id: wallet,
        amount: money(units),
        reason_code: WalletHoldReason::Payment,
        expires_at: Instant::parse("2027-01-01T00:00:00.000Z").unwrap(),
        held_for: ProviderHoldFor::Movement(world.movement()),
        approved_by: approved
            .iter()
            .map(|party| wallets::provider::ProviderApprover {
                party_id: *party,
                evidence_hash: kit_contract::Hash::parse(&"0".repeat(64)).unwrap(),
            })
            .collect(),
        hold_id: None,
    }
}

fn block(wallet: WalletId) -> Restriction {
    Restriction {
        id: key(9),
        wallet_id: wallet,
        source: WalletRestrictionSource::Dormancy,
        side: WalletRestrictionSide::Both,
        amount: None,
        reason_code: code("check"),
        reason_class: code("dormant"),
        order_ref: None,
        ends_at: None,
        review_on: None,
        set_by: "dormancy".to_owned(),
    }
}

async fn ask(
    world: &World,
    request: PlaceHoldRequest,
    count: &Count,
) -> Result<PlaceHoldResponse, Halt<wallets::WalletError>> {
    let provider = NativeProvider::new(world.wallets.clone(), world.database.clone());
    // The confirmation that the calling module hands on is that of the first approver.
    let person = request.approved_by.first().map(|one| one.party_id);
    let admitted = handed_on::<op::PlaceHold>(person, key(1));
    let mut context = world.context();
    provider
        .place_hold(&mut context, &admitted, request, count)
        .await
}

// Verifies: WAL-023, WAL-030.
#[tokio::test(flavor = "multi_thread")]
async fn a_repeat_gives_the_stored_answer_and_approves_nothing_new() {
    let world = World::new().await;
    let (owner, other) = (world.party(), world.party());
    let proposed = wallets::Proposed {
        party_id: other,
        right: wallets::WalletHolderRight::JointHolder,
        relation_id: None,
    };
    let opening = world.joint(1, owner, proposed, WalletSigning::AnyOne);
    let wallet = world.open(&opening).await.unwrap().wallet_id;
    world
        .run(async |w, tx| w.answer_invitation(tx, wallet, other, true).await)
        .await
        .unwrap();
    let bank = world.bank().await;
    let paid = crate::world::lines(
        wallets::Place::Account(bank),
        wallets::Place::Wallet(wallet),
        100,
    );
    let (intent, posting) = (crate::world::intent("fund"), world.posting());
    world
        .run(async |w, tx| w.post(tx, &intent, posting.clone(), &paid, &[]).await)
        .await
        .unwrap();

    let count = Count::default();
    let first = hold(&world, wallet, 40, &[owner]);
    let answer = ask(&world, first.clone(), &count).await.unwrap();
    assert_eq!(answer.available, money(60));

    // Both the signing rule and the wallet change between the two calls.
    world
        .run(async |w, tx| {
            w.set_signing(tx, wallet, owner, WalletSigning::All, &[])
                .await
        })
        .await
        .unwrap();
    world
        .run(async |w, tx| w.restrict(tx, &block(wallet)).await)
        .await
        .unwrap();

    let repeat = ask(&world, first.clone(), &count).await.unwrap();
    assert_eq!(repeat, answer);
    assert_eq!(count.0.load(Ordering::SeqCst), 1);
    assert_eq!(world.available(wallet).await, 60);

    // Other content under the same key is not carried out either.
    let mut changed = first;
    changed.amount = money(50);
    assert!(ask(&world, changed, &count).await.is_err());
    assert_eq!(world.available(wallet).await, 60);
}

/// An admitted call of `movement` under this key, with the confirmation of a person or none.
#[expect(
    clippy::disallowed_methods,
    reason = "the test stands in for the request layer"
)]
pub(crate) fn handed_on<O: Declared>(person: Option<PartyId>, nth: UuidText) -> Admitted<O> {
    let cell = CellId::parse("cel_01jv000000e00800000000000c").unwrap();
    let module = Module::Movement;
    let purpose = module.purposes().first().unwrap();
    let mut principal = Principal::module(cell, module, purpose).unwrap();
    if let Some(person) = person {
        let approval = ApprovalId::parse("apr_01m8qedc00e008000000000001").unwrap();
        let act = code("transfer");
        let content = Hash::parse(&"1".repeat(64)).unwrap();
        let approved = Approved::proven(approval, Strength::Approve, act, content);
        principal = principal.handing_on(person, approved);
    }
    let deadline = Instant::parse("2027-01-01T00:00:00.000Z").unwrap();
    Admitted::check(&Call::new(principal, deadline).with_key(nth)).unwrap()
}

/// Holds the answer of a change back until the test lets it go.
struct Held {
    reached: Notify,
    go: Notify,
}

impl CommitWith<DbStore, ProviderPosting> for Held {
    async fn commit(
        &self,
        _: &mut <DbStore as Store>::Transaction<'_>,
        _: &ProviderPosting,
    ) -> Result<(), Failure> {
        self.reached.notify_one();
        self.go.notified().await;
        Ok(())
    }
}

/// A change of the caller that adds nothing.
struct Nothing;

impl<A: Sync> CommitWith<DbStore, A> for Nothing {
    fn commit(
        &self,
        _: &mut <DbStore as Store>::Transaction<'_>,
        _: &A,
    ) -> impl Future<Output = Result<(), Failure>> + Send {
        ready(Ok(()))
    }
}

pub(crate) fn provider(world: &World) -> NativeProvider {
    NativeProvider::new(world.wallets.clone(), world.database.clone())
}

pub(crate) fn transfer(
    world: &World,
    from: ProviderPlace,
    to: ProviderPlace,
    units: i64,
) -> PostRequest {
    let line = |place, side| ProviderLine {
        place,
        side,
        amount: money(units),
    };
    PostRequest {
        movement_id: world.movement(),
        r#type: code("transfer"),
        lines: vec![line(from, LedgerSide::Debit), line(to, LedgerSide::Credit)],
        value_date: BusinessDate::parse("2026-03-10").unwrap(),
        approved_by: Vec::new(),
    }
}

pub(crate) async fn post(world: &World, nth: u32, request: PostRequest) -> ProviderPosting {
    let admitted = handed_on::<op::Post>(None, key(nth));
    provider(world)
        .post(&mut world.context(), &admitted, request, &Nothing)
        .await
        .unwrap()
}

async fn reverse(
    world: &World,
    nth: u32,
    posting: &ProviderPosting,
) -> Result<ProviderPosting, Halt<wallets::WalletError>> {
    let admitted = handed_on::<op::Reverse>(None, key(nth));
    let request = ReverseRequest {
        posting_id: posting.posting_id,
        lines: Vec::new(),
        reason_code: code("returned"),
    };
    let mut context = world.context();
    provider(world)
        .reverse(&mut context, &admitted, request, &Nothing)
        .await
}

pub(crate) async fn became(world: &World, nth: u32) -> Result<ProviderResult, String> {
    let admitted = handed_on::<op::GetPosting>(None, key(99));
    let request = GetPostingRequest { key: key(nth) };
    let answer = provider(world)
        .get_posting(&mut world.context(), &admitted, request)
        .await;
    answer
        .map(|answer| answer.result)
        .map_err(|refusal| format!("{refusal:?}"))
}

pub(crate) async fn funded(world: &World) -> (WalletId, WalletId, ProviderPlace) {
    let first = world.open(&world.main(1, world.party())).await.unwrap();
    let second = world.open(&world.main(2, world.party())).await.unwrap();
    let bank = ProviderPlace::Account(wallets::provider::ProviderAccount {
        account_code: code("1000"),
        owner_ref: None,
    });
    world.bank().await;
    (first.wallet_id, second.wallet_id, bank)
}

// Verifies: WAL-020, WAL-030.
#[tokio::test(flavor = "multi_thread")]
async fn a_posting_is_taken_back_once_and_not_from_a_blocked_wallet() {
    let world = World::new().await;
    let (first, second, bank) = funded(&world).await;
    let funding = transfer(&world, bank, ProviderPlace::Wallet(first), 100);
    post(&world, 1, funding).await;
    let paid = transfer(
        &world,
        ProviderPlace::Wallet(first),
        ProviderPlace::Wallet(second),
        30,
    );
    let paid = post(&world, 2, paid).await;

    // A block of the receiver stops the way back.
    let blocked = block(second);
    world
        .run(async |w, tx| w.restrict(tx, &blocked).await)
        .await
        .unwrap();
    assert!(reverse(&world, 3, &paid).await.is_err());
    assert_eq!(world.available(first).await, 70);
    let lifted = world
        .run(async |w, tx| {
            let source = WalletRestrictionSource::Dormancy;
            w.lift(tx, &blocked.id, source, "dormancy", None).await
        })
        .await;
    lifted.unwrap();

    let undone = reverse(&world, 3, &paid).await.unwrap();
    assert_eq!(world.available(first).await, 100);
    assert_eq!(world.available(second).await, 0);
    assert_eq!(reverse(&world, 3, &paid).await.unwrap(), undone);
    assert!(reverse(&world, 4, &paid).await.is_err());
    assert_eq!(world.available(first).await, 100);
}

// Verifies: WAL-020.
#[tokio::test(flavor = "multi_thread")]
async fn what_became_of_a_key_is_told_and_never_guessed_while_it_runs() {
    let world = World::new().await;
    let (first, _, bank) = funded(&world).await;
    assert_eq!(became(&world, 5).await, Ok(ProviderResult::NotKnown(true)));

    let held = Held {
        reached: Notify::new(),
        go: Notify::new(),
    };
    let request = transfer(&world, bank, ProviderPlace::Wallet(first), 100);
    let (provider_of_first, mut context) = (provider(&world), world.context());
    let admitted = handed_on::<op::Post>(None, key(5));
    let mut running = pin!(provider_of_first.post(&mut context, &admitted, request, &held));
    tokio::select! {
        _ = &mut running => panic!("the change did not wait"),
        () = held.reached.notified() => {}
    }
    let asked = became(&world, 5).await;
    assert!(asked.is_err(), "{asked:?}");
    held.go.notify_one();
    let done = running.await.unwrap();
    assert_eq!(became(&world, 5).await, Ok(ProviderResult::Posted(done)));
    // Asking has left nothing behind that would stand in the way of another key.
    assert_eq!(became(&world, 6).await, Ok(ProviderResult::NotKnown(true)));
    let admitted = handed_on::<op::PlaceHold>(None, key(6));
    let small = hold(&world, first, 10, &[]);
    provider(&world)
        .place_hold(&mut world.context(), &admitted, small, &Nothing)
        .await
        .unwrap();
}

// Verifies: WAL-020.
#[tokio::test(flavor = "multi_thread")]
async fn entries_are_listed_once_newest_first() {
    let world = World::new().await;
    let (first, second, bank) = funded(&world).await;
    let funding = transfer(&world, bank, ProviderPlace::Wallet(first), 100);
    post(&world, 1, funding).await;
    let paid = transfer(
        &world,
        ProviderPlace::Wallet(first),
        ProviderPlace::Wallet(second),
        30,
    );
    post(&world, 2, paid).await;

    let admitted = handed_on::<op::ListEntries>(None, key(7));
    let mut request = ProviderEntriesRequest {
        wallet_id: first,
        from_date: None,
        to_date: None,
        page_size: Some(1),
        page_token: None,
    };
    let mut seen = Vec::new();
    loop {
        let page = provider(&world)
            .list_entries(&mut world.context(), &admitted, request.clone())
            .await
            .unwrap();
        seen.extend(
            page.entries
                .iter()
                .map(|one| (one.side, one.amount, one.booked_after)),
        );
        request.page_token = page.next_page_token;
        if request.page_token.is_none() {
            break;
        }
    }
    assert_eq!(
        seen,
        [
            (WalletEntrySide::Outgoing, money(30), money(70)),
            (WalletEntrySide::Incoming, money(100), money(100)),
        ]
    );
    // A range of days is refused, not cut short.
    request.from_date = BusinessDate::parse("2026-03-01").ok();
    let ranged = provider(&world)
        .list_entries(&mut world.context(), &admitted, request)
        .await;
    assert!(ranged.is_err());
}

// Verifies: WAL-041.
#[tokio::test(flavor = "multi_thread")]
async fn a_confirmation_counts_only_from_the_evidence_of_the_call() {
    let world = World::new().await;
    let (owner, other) = (world.party(), world.party());
    let proposed = wallets::Proposed {
        party_id: other,
        right: wallets::WalletHolderRight::JointHolder,
        relation_id: None,
    };
    let opening = world.joint(1, owner, proposed, WalletSigning::AnyOne);
    let wallet = world.open(&opening).await.unwrap().wallet_id;
    world
        .run(async |w, tx| w.answer_invitation(tx, wallet, other, true).await)
        .await
        .unwrap();
    world.bank().await;
    let bank = ProviderPlace::Account(wallets::provider::ProviderAccount {
        account_code: code("1000"),
        owner_ref: None,
    });
    post(
        &world,
        1,
        transfer(&world, bank, ProviderPlace::Wallet(wallet), 100),
    )
    .await;

    // The request names the owner; the call carries no confirmation.
    let admitted = handed_on::<op::PlaceHold>(None, key(2));
    let named = hold(&world, wallet, 10, &[owner]);
    let refused = provider(&world)
        .place_hold(&mut world.context(), &admitted, named, &Nothing)
        .await;
    assert!(refused.is_err());
    assert_eq!(world.available(wallet).await, 100);
}

// Verifies: WAL-041.
// Example: WAL-041/a.
#[tokio::test(flavor = "multi_thread")]
async fn one_handed_on_confirmation_never_stands_for_all_holders() {
    let world = World::new().await;
    let (owner, other) = (world.party(), world.party());
    let proposed = wallets::Proposed {
        party_id: other,
        right: wallets::WalletHolderRight::JointHolder,
        relation_id: None,
    };
    let opening = world.joint(1, owner, proposed, WalletSigning::All);
    let wallet = world.open(&opening).await.unwrap().wallet_id;
    world
        .run(async |w, tx| w.answer_invitation(tx, wallet, other, true).await)
        .await
        .unwrap();
    let bank = world.bank().await;
    let paid = crate::world::lines(
        wallets::Place::Account(bank),
        wallets::Place::Wallet(wallet),
        100,
    );
    let (intent, posting) = (crate::world::intent("fund"), world.posting());
    world
        .run(async |w, tx| w.post(tx, &intent, posting.clone(), &paid, &[]).await)
        .await
        .unwrap();

    // A job and a mandate hand on nothing; a person hands on only their own confirmation,
    // whatever the request names.
    for (nth, person) in [(2, None), (3, Some(owner)), (4, Some(other))] {
        let admitted = handed_on::<op::PlaceHold>(person, key(nth));
        let named = hold(&world, wallet, 10, &[owner, other]);
        let refused = provider(&world)
            .place_hold(&mut world.context(), &admitted, named, &Nothing)
            .await;
        assert!(
            matches!(
                &refused,
                Err(kit_contract::Halt::Passed(passed))
                    if format!("{passed:?}").contains("HOLDER_APPROVAL_MISSING")
            ),
            "{:?}",
            refused.err().map(|halt| format!("{halt:?}"))
        );
        assert_eq!(world.available(wallet).await, 100);
    }
}

/// The call of a module that hands on the kept confirmations of these persons; nothing if the
/// principal refuses the list.
#[expect(
    clippy::disallowed_methods,
    reason = "the test plays movement, and modules that may not hand on confirmations"
)]
fn kept_call(
    module: Module,
    confirmed: &[(PartyId, u8, u8)],
    nth: u32,
) -> Option<Admitted<op::PlaceHold>> {
    let cell = CellId::parse("cel_01jv000000e00800000000000c").unwrap();
    let purpose = module.purposes().first().unwrap();
    let all = confirmed
        .iter()
        .map(|&(party, approval, content)| KeptApproval {
            party,
            approval: ApprovalId::parse(&format!("apr_01m8qedc00e00800000000000{approval}"))
                .unwrap(),
            content: [content; 32],
        })
        .collect();
    let principal = Principal::module(cell, module, purpose)
        .unwrap()
        .with_kept(all)?;
    let deadline = Instant::parse("2027-01-01T00:00:00.000Z").unwrap();
    Some(Admitted::check(&Call::new(principal, deadline).with_key(key(nth))).unwrap())
}

// Verifies: WAL-041.
#[tokio::test(flavor = "multi_thread")]
async fn kept_confirmations_count_each_holder_once_and_only_from_the_engine() {
    let world = World::new().await;
    let (owner, other) = (world.party(), world.party());
    let holder = Proposed {
        party_id: other,
        right: WalletHolderRight::JointHolder,
        relation_id: None,
    };
    let opened = world
        .open(&world.joint(90, owner, holder, WalletSigning::All))
        .await
        .unwrap();
    let wallet = opened.wallet_id;
    world
        .run(async |w, tx| w.answer_invitation(tx, wallet, other, true).await)
        .await
        .unwrap();
    let bank = world.bank().await;
    let paid = crate::world::lines(
        wallets::Place::Account(bank),
        wallets::Place::Wallet(wallet),
        100,
    );
    let (intent, posting) = (crate::world::intent("fundjoint"), world.posting());
    world
        .run(async |w, tx| w.post(tx, &intent, posting.clone(), &paid, &[]).await)
        .await
        .unwrap();
    // One person twice, one approval twice and two contents are no list at all.
    for twice in [
        [(owner, 1, 1), (owner, 2, 1)],
        [(owner, 1, 1), (other, 1, 1)],
        [(owner, 1, 1), (other, 2, 2)],
    ] {
        assert!(kept_call(Module::Movement, &twice, 91).is_none());
    }
    assert!(kept_call(Module::Movement, &[], 91).is_none());
    let provider = NativeProvider::new(world.wallets.clone(), world.database.clone());
    let ask = async |admitted: Admitted<op::PlaceHold>| {
        // What the request lists is not believed; only the evidence of the call is.
        let request = hold(&world, wallet, 10, &[owner, other]);
        let mut context = world.context();
        provider
            .place_hold(&mut context, &admitted, request, &Count::default())
            .await
    };
    let alone = ask(kept_call(Module::Movement, &[(owner, 1, 1)], 92).unwrap()).await;
    assert!(alone.is_err(), "{alone:?}");
    let both = [(owner, 1, 1), (other, 2, 1)];
    let foreign = ask(kept_call(Module::Risk, &both, 93).unwrap()).await;
    assert!(foreign.is_err(), "{foreign:?}");
    assert_eq!(world.available(wallet).await, 100);
    let all = ask(kept_call(Module::Movement, &both, 94).unwrap())
        .await
        .unwrap();
    assert_eq!(all.available, money(90));
}

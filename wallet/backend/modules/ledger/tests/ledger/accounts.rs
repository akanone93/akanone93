// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The life of an account.

use kit_ids::LedgerAccountId;
use kit_money::Currency;
use ledger::{
    CloseAccountRequest, Fault, LedgerAccount, LedgerAccountPolicy, LedgerAccountStatus,
    OpenAccountRequest, SetAccountStatusRequest,
};

use crate::world::{World, code, module, money, refusal};

use LedgerAccountStatus::{Blocked, Closed, CreditBlocked, DebitBlocked, Open};

impl World {
    async fn set(
        &self,
        by: &str,
        account_id: LedgerAccountId,
        status: LedgerAccountStatus,
    ) -> Result<LedgerAccount, Fault> {
        let request = SetAccountStatusRequest {
            account_id,
            status,
            reason_code: code("suspicion"),
        };
        let done = self
            .change("ledger.SetAccountStatus", async |ledger, tx| {
                ledger.set_account_status(tx, &module(by), &request).await
            })
            .await?;
        Ok(done.account)
    }

    async fn close(&self, account_id: LedgerAccountId) -> Result<LedgerAccount, Fault> {
        let request = CloseAccountRequest { account_id };
        let done = self
            .change("ledger.CloseAccount", async |ledger, tx| {
                ledger.close_account(tx, &module("wallets"), &request).await
            })
            .await?;
        Ok(done.account)
    }
}

// Verifies: LED-001, LED-002.
#[tokio::test(flavor = "multi_thread")]
async fn an_account_takes_class_side_and_policy_from_the_chart() {
    let world = World::new().await;
    let request = world.request("2000");
    let account = world.open(request.clone()).await.unwrap();
    assert_eq!(account.code, request.code);
    assert_eq!(
        (account.class.code(), account.normal_side.code()),
        ("liability", "credit")
    );
    assert_eq!(account.policy, LedgerAccountPolicy::NoOverdraft);
    assert_eq!(account.owner_ref, request.owner_ref);
    assert_eq!(
        (account.status, account.busy, account.closed_at),
        (Open, false, None)
    );
    let unknown = OpenAccountRequest {
        code: code("2099"),
        ..world.request("2000")
    };
    let before = world.stored();
    assert_eq!(
        refusal(world.open(unknown).await),
        "WLT-1011 UNKNOWN_ACCOUNT_CODE"
    );
    assert_eq!(world.stored(), before);
}

// Verifies: LED-003.
#[tokio::test(flavor = "multi_thread")]
async fn the_same_owner_code_and_currency_get_the_same_account() {
    let world = World::new().await;
    let request = world.request("2000");
    let opened = futures(8, async || world.open(request.clone()).await.unwrap().id).await;
    assert!(
        opened.iter().all(|id| *id == opened[0]),
        "also at the same moment"
    );
    let other_currency = OpenAccountRequest {
        currency: Currency::parse("USD").unwrap(),
        ..request.clone()
    };
    assert_ne!(world.open(other_currency).await.unwrap().id, opened[0]);
    let nobody = OpenAccountRequest {
        owner_ref: None,
        ..world.request("3000")
    };
    let first = world.open(nobody.clone()).await.unwrap().id;
    assert_eq!(world.open(nobody).await.unwrap().id, first);
    world.close(opened[0]).await.unwrap();
    let new = futures(8, async || world.open(request.clone()).await.unwrap()).await;
    assert!(new.iter().all(|account| account.id == new[0].id));
    assert_ne!(new[0].id, opened[0]);
    assert_eq!(new[0].status, ledger::LedgerAccountStatus::Open);
}

/// The same work several times at once.
async fn futures<T>(times: usize, work: impl AsyncFn() -> T) -> Vec<T> {
    let mut waiting: Vec<_> = (0..times).map(|_| Box::pin(work())).collect();
    let mut done = Vec::new();
    core::future::poll_fn(|cx| {
        waiting.retain_mut(|one| match one.as_mut().poll(cx) {
            core::task::Poll::Ready(value) => {
                done.push(value);
                false
            }
            core::task::Poll::Pending => true,
        });
        if waiting.is_empty() {
            core::task::Poll::Ready(())
        } else {
            core::task::Poll::Pending
        }
    })
    .await;
    done
}

// Verifies: LED-004.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_policy_overdraft_has_a_limit_and_always_has() {
    let world = World::new().await;
    let limited = |policy, limit| OpenAccountRequest {
        policy: Some(policy),
        overdraft_limit: limit,
        ..world.request("2000")
    };
    let dollars = kit_money::Money::new(Currency::parse("USD").unwrap(), 5);
    for request in [
        limited(LedgerAccountPolicy::Overdraft, None),
        limited(LedgerAccountPolicy::Overdraft, Some(money(0))),
        limited(LedgerAccountPolicy::Overdraft, Some(money(-5))),
        limited(LedgerAccountPolicy::Overdraft, Some(dollars)),
        limited(LedgerAccountPolicy::NoOverdraft, Some(money(5))),
        limited(LedgerAccountPolicy::Unbounded, Some(money(5))),
    ] {
        let answer = refusal(world.open(request).await);
        assert_eq!(answer, "InvalidRequest { field: \"overdraft_limit\" }");
    }
    let account = world.overdraft_account(70).await;
    assert_eq!(world.amounts(account).await, (0, 0, 70));
    let bank = world.account("1000").await;
    let all = world.transfer("all", account, bank, 70);
    world.post(&all).await.unwrap();
    assert_eq!(world.amounts(account).await, (-70, 0, 0));
    let more = refusal(world.post(&world.transfer("more", account, bank, 1)).await);
    assert_eq!(more, "WLT-1003 INSUFFICIENT_FUNDS");
}

// Verifies: LED-005.
#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_side_and_a_closed_account_refuse_every_line() {
    let world = World::new().await;
    let cases = [
        (DebitBlocked, "WLT-1002 ACCOUNT_BLOCKED", ""),
        (CreditBlocked, "", "WLT-1002 ACCOUNT_BLOCKED"),
        (
            Blocked,
            "WLT-1002 ACCOUNT_BLOCKED",
            "WLT-1002 ACCOUNT_BLOCKED",
        ),
    ];
    for (status, of_debit, of_credit) in cases {
        let (wallet, bank) = world.funded(100).await;
        assert_eq!(
            world.set("risk", wallet, status).await.unwrap().status,
            status
        );
        let out = world.transfer(&format!("out/{wallet}"), wallet, bank, 1);
        let credit = world.transfer(&format!("in/{wallet}"), bank, wallet, 1);
        for (posting, expected) in [(out, of_debit), (credit, of_credit)] {
            let before = world.stored();
            match world.post(&posting).await {
                Ok(_) => assert_eq!(expected, "", "{status:?}"),
                refused => {
                    assert_eq!(refusal(refused), expected, "{status:?}");
                    assert_eq!(world.stored(), before);
                }
            }
        }
    }
    let (empty, bank) = world.funded(0).await;
    let closed = world.close(empty).await.unwrap();
    assert_eq!(closed.status, Closed);
    assert!(closed.closed_at.is_some());
    let posting = world.transfer("late", bank, empty, 1);
    assert_eq!(
        refusal(world.post(&posting).await),
        "WLT-1004 ACCOUNT_CLOSED"
    );
    assert_eq!(refusal(world.close(empty).await), "WLT-1004 ACCOUNT_CLOSED");
    assert_eq!(
        refusal(world.set("risk", empty, Open).await),
        "WLT-1004 ACCOUNT_CLOSED"
    );
    world.agrees();
}

// Verifies: LED-005.
#[tokio::test(flavor = "multi_thread")]
async fn a_block_is_lifted_only_by_the_module_that_set_it() {
    let world = World::new().await;
    let (wallet, _) = world.funded(100).await;
    world.set("risk", wallet, DebitBlocked).await.unwrap();
    let before = world.stored();
    let refused = refusal(world.set("wallets", wallet, Open).await);
    assert_eq!(refused, "WLT-1002 ACCOUNT_BLOCKED");
    let sideways = refusal(world.set("risk", wallet, CreditBlocked).await);
    assert_eq!(sideways, "InvalidRequest { field: \"status\" }");
    let closing = refusal(world.set("risk", wallet, Closed).await);
    assert_eq!(closing, "InvalidRequest { field: \"status\" }");
    assert_eq!(
        refusal(world.close(wallet).await),
        "WLT-1002 ACCOUNT_BLOCKED"
    );
    world.set("risk", wallet, DebitBlocked).await.unwrap();
    assert_eq!(world.stored(), before, "the present status changes nothing");
    world.set("risk", wallet, Open).await.unwrap();
    assert_eq!(world.events("accountStatusChanged"), "2");
    let history = world.db.ask(
        "SELECT string_agg(concat_ws(' ', old_status, new_status, reason_code, changed_by), ', '
            ORDER BY change_no) FROM ledger.account_change",
    );
    assert_eq!(
        history,
        "open debit_blocked suspicion risk, debit_blocked open suspicion risk"
    );
}

// Verifies: LED-006.
#[tokio::test(flavor = "multi_thread")]
async fn an_account_with_money_cannot_be_closed() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(1).await;
    let before = world.stored();
    assert_eq!(
        refusal(world.close(wallet).await),
        "WLT-1010 ACCOUNT_NOT_EMPTY"
    );
    assert_eq!(world.stored(), before);
    world
        .post(&world.transfer("rest", wallet, bank, 1))
        .await
        .unwrap();
    assert_eq!(world.close(wallet).await.unwrap().status, Closed);
    assert_eq!(world.events("accountStatusChanged"), "1");
    let unknown = LedgerAccountId::new(&*world.clock, &*world.random);
    assert_eq!(
        refusal(world.close(unknown).await),
        "WLT-1001 ACCOUNT_NOT_FOUND"
    );
}

// Verifies: LED-007.
#[tokio::test(flavor = "multi_thread")]
async fn no_column_can_hold_a_name_or_free_text() {
    let world = World::new().await;
    // Every column of text has a rule for its form, or repeats one that has.
    let free = world.db.ask(
        "SELECT string_agg(DISTINCT c.relname || '.' || a.attname, ' '
                ORDER BY c.relname || '.' || a.attname)
         FROM pg_class AS c JOIN pg_attribute AS a ON a.attrelid = c.oid AND a.attnum > 0
         WHERE c.relnamespace = 'ledger'::regnamespace AND c.relkind IN ('r', 'p')
            AND NOT c.relispartition AND a.atttypid = 'text'::regtype
            -- Copies that the event tables of the kit keep of checked columns.
            AND (c.relname, a.attname) NOT IN (('kit_deliveries', 'kind'),
                ('kit_deliveries', 'subject'), ('kit_outbox', 'subject'))
            AND NOT EXISTS (SELECT FROM pg_constraint AS k WHERE k.conrelid = c.oid
                AND k.contype = 'c' AND a.attnum = ANY (k.conkey)
                AND pg_get_constraintdef(k.oid) ~ ('\\m' || a.attname || '\\M.*(~|ANY|=)'))",
    );
    assert_eq!(free, "");
}

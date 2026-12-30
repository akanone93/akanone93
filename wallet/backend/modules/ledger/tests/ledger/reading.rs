// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Balances and lists.

use kit_ids::{Instant, LedgerAccountId};
use ledger::{
    Fault, GetBalanceAtRequest, GetBalanceAtResponse, GetBalancesRequest, LedgerMoment,
    LedgerOrder, LinePage, ListAccountsRequest, ListAccountsResponse, ListLinesRequest,
};

use crate::world::{DAY, World, code, date, money, refusal};

impl World {
    pub(crate) async fn balances_at(
        &self,
        account: LedgerAccountId,
        moment: LedgerMoment,
    ) -> Result<GetBalanceAtResponse, Fault> {
        let request = GetBalanceAtRequest {
            account_ids: vec![account],
            moment,
        };
        self.context()
            .read(async |rx| self.ledger.get_balance_at(rx, &request).await)
            .await
    }

    async fn accounts(&self, request: &ListAccountsRequest) -> Result<ListAccountsResponse, Fault> {
        self.context()
            .read(async |rx| self.ledger.list_accounts(rx, request).await)
            .await
    }

    async fn lines(&self, request: &ListLinesRequest) -> Result<LinePage, Fault> {
        self.context()
            .read(async |rx| self.ledger.list_lines(rx, request).await)
            .await
    }

    /// Every line of a list, page by page, as `(account, units)`.
    pub(crate) async fn all_lines(
        &self,
        mut request: ListLinesRequest,
    ) -> Vec<(LedgerAccountId, i64)> {
        let mut found = Vec::new();
        loop {
            let page = self.lines(&request).await.unwrap();
            found.extend(
                page.lines
                    .iter()
                    .map(|line| (line.account_id, line.amount.minor_units())),
            );
            if page.next_page_token.is_none() {
                return found;
            }
            request.page_token = page.next_page_token;
        }
    }
}

pub(crate) const NO_LINES: ListLinesRequest = ListLinesRequest {
    account_id: None,
    movement_id: None,
    code: None,
    business_date: None,
    page_size: Some(1),
    page_token: None,
    order_by: None,
};

// Verifies: LED-050, LED-051.
#[tokio::test(flavor = "multi_thread")]
async fn balances_are_read_from_one_state_and_for_past_moments() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(500).await;
    let request = GetBalancesRequest {
        account_ids: vec![bank, wallet],
    };
    let read = world
        .context()
        .read(async |rx| world.ledger.get_balances(rx, &request).await)
        .await
        .unwrap();
    let found: Vec<_> = read
        .balances
        .iter()
        .map(|b| (b.account_id, b.booked, b.last_seq, b.as_of))
        .collect();
    assert_eq!(found[0].0, bank);
    assert_eq!(
        (found[1].0, found[1].1, found[1].2),
        (wallet, money(500), 1)
    );
    assert_eq!(found[0].3, found[1].3, "one time for all");
    let between = world.later(2);
    world.pass(between).await;
    let posting = world.transfer("more", bank, wallet, 100);
    world.post(&posting).await.unwrap();
    let past = world
        .balances_at(wallet, LedgerMoment::Instant(between))
        .await;
    assert_eq!(past.unwrap().balances[0].booked, money(500));
    let future = LedgerMoment::Instant(world.later(60_000));
    let old = Instant::from_unix_millis(world.later(0).unix_millis() - 400 * 86_400_000).unwrap();
    for moment in [future, LedgerMoment::Instant(old)] {
        let refused = world.balances_at(wallet, moment).await;
        assert_eq!(refusal(refused), "InvalidRequest { field: \"instant\" }");
    }
    let open = world
        .balances_at(wallet, LedgerMoment::BusinessDate(date(DAY)))
        .await;
    assert_eq!(refusal(open), "InvalidRequest { field: \"business_date\" }");
    let unknown = LedgerAccountId::new(&*world.clock, &*world.random);
    let missing = world
        .balances_at(unknown, LedgerMoment::Instant(between))
        .await;
    assert_eq!(refusal(missing), "WLT-1001 ACCOUNT_NOT_FOUND");
}

// Verifies: LED-052.
#[tokio::test(flavor = "multi_thread")]
async fn accounts_and_lines_are_listed_in_pages_both_ways() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(500).await;
    let posting = world.transfer("p", wallet, bank, 7);
    world.post(&posting).await.unwrap();
    let all = [(bank, 500), (wallet, 500), (wallet, 7), (bank, 7)];
    let oldest = Some(LedgerOrder::OldestFirst);
    let by_account = ListLinesRequest {
        account_id: Some(wallet),
        order_by: oldest,
        ..NO_LINES
    };
    assert_eq!(world.all_lines(by_account).await, [all[1], all[2]]);
    let newest = ListLinesRequest {
        account_id: Some(wallet),
        ..NO_LINES
    };
    assert_eq!(world.all_lines(newest).await, [all[2], all[1]]);
    let by_movement = ListLinesRequest {
        movement_id: Some(posting.movement_id),
        order_by: oldest,
        ..NO_LINES
    };
    assert_eq!(world.all_lines(by_movement).await, [all[2], all[3]]);
    let by_code = ListLinesRequest {
        code: Some(code("1000")),
        business_date: Some(date(DAY)),
        order_by: oldest,
        ..NO_LINES
    };
    assert_eq!(world.all_lines(by_code).await, [all[0], all[3]]);
    let by_day = ListLinesRequest {
        business_date: Some(date("2026-03-09")),
        ..NO_LINES
    };
    assert_eq!(world.all_lines(by_day).await, []);
    let mut every = ListAccountsRequest {
        code: None,
        class: None,
        owner_ref: None,
        currency: None,
        status: None,
        page_size: Some(1),
        page_token: None,
        order_by: oldest,
    };
    let first = world.accounts(&every).await.unwrap();
    assert_eq!(first.accounts[0].id, bank);
    every.page_token = first.next_page_token;
    let second = world.accounts(&every).await.unwrap();
    assert_eq!(second.accounts[0].id, wallet);
    assert_eq!(second.next_page_token, None);
    let owned = ListAccountsRequest {
        owner_ref: second.accounts[0].owner_ref.clone(),
        page_size: None,
        page_token: None,
        ..every.clone()
    };
    let owned = world.accounts(&owned).await.unwrap().accounts;
    assert_eq!((owned.len(), owned[0].id), (1, wallet));
    for size in [0, 101] {
        every.page_size = Some(size);
        let refused = world.accounts(&every).await;
        assert_eq!(refusal(refused), "InvalidRequest { field: \"page_size\" }");
        let lines = ListLinesRequest {
            page_size: Some(size),
            ..NO_LINES
        };
        assert!(world.lines(&lines).await.is_err());
    }
}

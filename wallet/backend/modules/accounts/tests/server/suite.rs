// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module passes the suite of its interface for the operations that are built.

use std::sync::atomic::Ordering;

use accounts::*;
use kit_contract::suite::Bench;
use kit_contract::testing::{COMPANY, OTHER_PERSON, PERSON};
use kit_contract::{Body, Call, Door, Halted, Operation, enter, leave};
use kit_db::Cause;
use kit_ids::Instant;

use crate::world::*;

macro_rules! reads {
    ($self:ident, $call:ident, $request:ident, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $self.0.context();
        let answer = $self
            .0
            .module
            .$method(&mut context, &admitted, request)
            .await;
        Ok(leave(&answer.map_err(Halted::from)?))
    }};
}

macro_rules! writes {
    ($self:ident, $call:ident, $request:ident, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $self.0.context();
        let module = &$self.0.module;
        let answer = context
            .transaction_boxed::<_, Stopped, _>(Cause::operation("account.Test"), |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(async move {
                    let answer = module.$method(tx, admitted, request).await;
                    answer.map_err(|refused| Stopped(Halted::from(refused)))
                })
            })
            .await;
        Ok(leave(&answer.map_err(|stopped| stopped.0)?))
    }};
}

macro_rules! acts {
    ($self:ident, $call:ident, $request:ident, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $self.0.context();
        let answer = $self
            .0
            .module
            .$method(&mut context, &admitted, request)
            .await;
        Ok(leave(&answer.map_err(Halted::from)?))
    }};
}

/// A refusal ends the transaction without a change.
struct Stopped(Halted);

impl From<kit_db::DbError> for Stopped {
    fn from(error: kit_db::DbError) -> Self {
        panic!("the database failed: {error:?}")
    }
}

struct Real(World, &'static [Operation], usize);

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        self.1
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        match operation {
            "List" => reads!(self, call, request, List, list),
            "Get" => reads!(self, call, request, Get, get),
            "ListEntries" => reads!(self, call, request, ListEntries, list_entries),
            "GetEntry" => reads!(self, call, request, GetEntry, get_entry),
            "Search" => reads!(self, call, request, Search, search),
            "GetReceipt" => reads!(self, call, request, GetReceipt, get_receipt),
            "VerifyDocument" => reads!(self, call, request, VerifyDocument, verify_document),
            "LinkBankAccount" => {
                acts!(self, call, request, LinkBankAccount, link_bank_account)
            }
            "UnlinkBankAccount" => {
                writes!(self, call, request, UnlinkBankAccount, unlink_bank_account)
            }
            "SetNickname" => writes!(self, call, request, SetNickname, set_nickname),
            "SetHidden" => writes!(self, call, request, SetHidden, set_hidden),
            "SetOrder" => writes!(self, call, request, SetOrder, set_order),
            "SetNote" => acts!(self, call, request, SetNote, set_note),
            "GetPreferences" => reads!(self, call, request, GetPreferences, get_preferences),
            "SetPreferences" => writes!(self, call, request, SetPreferences, set_preferences),
            "ListDocuments" => reads!(self, call, request, ListDocuments, list_documents),
            "ListBankAccounts" => reads!(self, call, request, ListBankAccounts, list_bank_accounts),
            "RequestStatement" => {
                acts!(self, call, request, RequestStatement, request_statement)
            }
            "GetStatement" => reads!(self, call, request, GetStatement, get_statement),
            "PrepareDocument" => acts!(self, call, request, PrepareDocument, prepare_document),
            "Share" => reads!(self, call, request, Share, share),
            "PrepareTopUp" => acts!(self, call, request, PrepareTopUp, prepare_top_up),
            "RequestMiniStatement" => {
                writes!(
                    self,
                    call,
                    request,
                    RequestMiniStatement,
                    request_mini_statement
                )
            }
            "ImportEntries" => writes!(self, call, request, ImportEntries, import_entries),
            "RebuildIndex" => acts!(self, call, request, RebuildIndex, rebuild_index),
            _ => Err(kit_contract::unknown_operation()),
        }
    }
}

/// Says that every approval is of its request; `linking.rs` tests the approvals.
struct Yes;

impl Approvals for Yes {
    fn linking<'a>(&'a self, question: LinkQuestion<'a>) -> Asking<'a, LinkApproval> {
        let yes = LinkApproval::Yes {
            approval: question.approval,
            party: question.party,
        };
        Box::pin(core::future::ready(Ok(yes)))
    }
}

const COUNT: &str = "SELECT (SELECT count(*) FROM accounts.link) + (SELECT count(*) FROM \
    accounts.entry) + (SELECT count(*) FROM accounts.note) + (SELECT count(*) FROM \
    accounts.preference) + (SELECT count(*) FROM accounts.request) + (SELECT count(*) FROM \
    accounts.document) + (SELECT count(*) FROM accounts.paper) + (SELECT count(*) FROM \
    accounts.mini)";

fn count(world: &World) -> usize {
    world.db.ask(COUNT).parse().unwrap()
}

const OTHER_WALLET: &str = "wal_01m8qedc00e008000000000009";

async fn unlink(world: &World) {
    let admitted = ask::<op::UnlinkBankAccount>(kit_contract::Caller::Customer);
    let request = UnlinkBankAccountRequest {
        account_id: entity(BANK),
    };
    change!(world, unlink_bank_account, admitted, request).unwrap();
}

async fn import(world: &World) {
    let admitted = keyed_call::<op::ImportEntries>(kit_contract::Caller::System, 77);
    let request = kit_contract::suite::request::<op::ImportEntries>(CASES, "a batch is taken over");
    change!(world, import_entries, admitted, request.unwrap()).unwrap();
}

async fn prefer(world: &World) {
    let admitted = ask::<op::SetPreferences>(kit_contract::Caller::Customer);
    let request = SetPreferencesRequest {
        preferences: AccountPreferences {
            amounts_hidden: true,
            start_sections: vec![code("accounts")],
            quick_actions: vec![code("send")],
            widget_amounts: false,
        },
    };
    change!(world, set_preferences, admitted, request).unwrap();
}

/// What the samples of statements, letters and top-ups take for granted.
async fn papers_given(world: &World, given: &str) {
    match given {
        "a statement is ready" => {
            world.paper("rpt_01m8qedc00e008000000000001");
            world.make().await;
        }
        "production has failed" => {
            world.paper("rpt_01m8qedc00e008000000000001");
            world.desk.state().closing += 1;
            world.make().await;
        }
        "no balance was ever read" => {
            world.fakes.state().balances.remove(WALLET);
        }
        "the reading of the bank account is older than allowed" => {
            world.bank(1);
            let mut old = reading("XAF", 9900, 10_000);
            old.as_of = at("2026-12-01T08:55:00.000Z");
            world
                .fakes
                .state()
                .balances
                .insert("core-1".to_owned(), old);
        }
        "the bank account is dormant" => {
            world.bank(1);
            world.dormant();
        }
        "three were sent today" => {
            for key in 1..=3 {
                assert_eq!(world.mini(key).await, "");
            }
        }
        _ => {}
    }
}

async fn stage(given: &str) -> World {
    let world = World::new().await.approving(Yes);
    world.fakes.state().history = Vec::new();
    let views = given == "the person may only view the account";
    for party in [PERSON, COMPANY] {
        let (right, relation) = if views {
            (AccountRight::Viewer, Some("rel_01m8qedc00e008000000000001"))
        } else {
            (AccountRight::Owner, None)
        };
        world
            .held(party, WALLET, AccountKind::Wallet, "XAF", right, relation)
            .await;
    }
    world
        .fakes
        .state()
        .balances
        .insert(WALLET.to_owned(), reading("XAF", 9900, 10_000));
    world
        .linked(OTHER_PERSON, OTHER_WALLET, AccountKind::Wallet, "XAF")
        .await;
    world
        .seen(
            OTHER_WALLET,
            &[item("line_other", Some(9), AccountEntryState::Completed)],
        )
        .await;
    world.bank_core();
    let linked = ["linked", "removed", "order is set"];
    if linked.iter().any(|word| given.contains(word)) {
        world.bank(1);
    }
    if given == "two bank accounts are linked" {
        world.bank(2);
    }
    if given == "the link is removed" {
        unlink(&world).await;
    }
    papers_given(&world, given).await;
    if given == "the batch was taken over" {
        import(&world).await;
    }
    if given == "preferences are set" {
        prefer(&world).await;
    }
    // The entry of the samples has the ID and the time that its sample names.
    let millis = 0x0193_a9d6_e000;
    world.clock.set(Instant::from_unix_millis(millis).unwrap());
    world.random.0.store(2, Ordering::SeqCst);
    world
        .seen(
            WALLET,
            &[item("line_9", Some(1), AccountEntryState::Completed)],
        )
        .await;
    world.clock.set(at(NOW));
    let state = match given {
        "the payment is pending" => AccountEntryState::Pending,
        _ => AccountEntryState::Completed,
    };
    let second = movement_id(2).to_string();
    world.seen(WALLET, &[item("line_2", Some(2), state)]).await;
    {
        let mut fakes = world.fakes.state();
        let first = movement(1, AccountEntryState::Completed);
        fakes.movements.insert(MOVEMENT.to_owned(), first);
        fakes.movements.insert(second, movement(2, state));
    }
    if given == "a receipt was issued" {
        world.random.0.store(0, Ordering::SeqCst);
        let admitted = ask::<op::GetReceipt>(kit_contract::Caller::Customer);
        let request = GetReceiptRequest {
            movement_id: movement_id(1),
            format: AccountFormat::Pdf,
            language: None,
            position: 0,
        };
        let mut context = world.context();
        world
            .module
            .get_receipt(&mut context, &admitted, request)
            .await
            .unwrap();
    }
    world.random.0.store(20, Ordering::SeqCst);
    world
}

struct Built(&'static [Operation]);

impl Bench for Built {
    type Door = Real;

    async fn stage(&self, given: &str) -> Real {
        let world = stage(given).await;
        let before = count(&world);
        Real(world, self.0, before)
    }

    async fn effects(&self, door: &Real) -> usize {
        count(&door.0).saturating_sub(door.2)
    }
}

/// The operations whose place in the list has this rest by six, so that parts run at once.
async fn part(rest: usize) {
    let own: Vec<Operation> = (OPERATIONS.iter().enumerate())
        .filter(|(at, _)| at % 6 == rest)
        .map(|(_, operation)| *operation)
        .collect();
    let own: &'static [Operation] = own.leak();
    let cases: Vec<serde_json::Value> = serde_json::from_str(CASES).unwrap();
    let mine = |case: &&serde_json::Value| own.iter().any(|o| case["operation"] == o.name);
    let cases: Vec<&serde_json::Value> = cases.iter().filter(mine).collect();
    let seen = |code: &str| cases.iter().any(|case| case["refusal"]["code"] == code);
    // The errors whose samples belong to another part; every error has one, or the suite of
    // the fake, which runs whole, says so.
    let elsewhere: Vec<_> = <AccountError as kit_contract::ContractError>::codes()
        .into_iter()
        .filter(|code| !seen(&code.to_string()))
        .collect();
    let cases = serde_json::to_string(&cases).unwrap();
    let bench = Built(own);
    let found = kit_contract::suite::run::<_, AccountError>(&bench, own, &cases, &elsewhere);
    assert_eq!(found.await, Vec::<String>::new());
}

macro_rules! parts {
    ($($name:ident = $rest:literal;)*) => {$(
        #[tokio::test]
        async fn $name() {
            part($rest).await;
        }
    )*};
}

parts! {
    the_module_passes_the_suite_1 = 0;
    the_module_passes_the_suite_2 = 1;
    the_module_passes_the_suite_3 = 2;
    the_module_passes_the_suite_4 = 3;
    the_module_passes_the_suite_5 = 4;
    the_module_passes_the_suite_6 = 5;
}

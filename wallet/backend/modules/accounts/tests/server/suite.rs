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

const LATER: [&str; 6] = [
    "RequestStatement",
    "GetStatement",
    "PrepareDocument",
    "Share",
    "PrepareTopUp",
    "RequestMiniStatement",
];

/// A refusal ends the transaction without a change.
struct Failed(Halted);

impl From<kit_db::DbError> for Failed {
    fn from(error: kit_db::DbError) -> Self {
        panic!("the database failed: {error:?}")
    }
}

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
            .transaction_boxed::<_, Failed, _>(Cause::operation("account.Test"), |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(async move {
                    let answer = module.$method(tx, admitted, request).await;
                    answer.map_err(|refused| Failed(Halted::from(refused)))
                })
            })
            .await;
        Ok(leave(&answer.map_err(|failed| failed.0)?))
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
            "LinkBankAccount" => acts!(self, call, request, LinkBankAccount, link_bank_account),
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
            "ImportEntries" => writes!(self, call, request, ImportEntries, import_entries),
            "RebuildIndex" => acts!(self, call, request, RebuildIndex, rebuild_index),
            _ => Err(kit_contract::unknown_operation()),
        }
    }
}

const COUNT: &str = "SELECT (SELECT count(*) FROM accounts.link) + (SELECT count(*) FROM \
    accounts.entry) + (SELECT count(*) FROM accounts.note) + (SELECT count(*) FROM \
    accounts.preference) + (SELECT count(*) FROM accounts.request) + (SELECT count(*) FROM \
    accounts.document)";

fn count(world: &World) -> usize {
    world.db.ask(COUNT).parse().unwrap()
}

const OTHER_WALLET: &str = "wal_01m8qedc00e008000000000009";

async fn unlink(world: &World) {
    let admitted = ask::<op::UnlinkBankAccount>(kit_contract::Caller::Customer);
    let request = UnlinkBankAccountRequest {
        account_id: entity(BANK),
    };
    let mut context = world.context();
    let module = &world.module;
    context
        .transaction_boxed::<_, kit_db::DbError, _>(Cause::operation("account.Test"), |tx| {
            let (admitted, request) = (&admitted, request.clone());
            Box::pin(async move {
                module
                    .unlink_bank_account(tx, admitted, request)
                    .await
                    .unwrap();
                Ok(())
            })
        })
        .await
        .unwrap();
}

async fn import(world: &World) {
    let operation = <op::ImportEntries as kit_contract::Declared>::OPERATION;
    let call = kit_contract::testing::Ask::new(operation, kit_contract::Caller::System);
    let call = call.unwrap().call().unwrap();
    let key = kit_contract::UuidText::parse("01890a5d-ac96-774b-bcce-b302099a8077").unwrap();
    let admitted: kit_contract::Admitted<op::ImportEntries> =
        kit_contract::Admitted::check(&call.with_key(key)).unwrap();
    let request = kit_contract::suite::request::<op::ImportEntries>(CASES, "a batch is taken over");
    let request = request.unwrap();
    let mut context = world.context();
    let module = &world.module;
    context
        .transaction_boxed::<_, kit_db::DbError, _>(Cause::operation("account.Test"), |tx| {
            let (admitted, request) = (&admitted, request.clone());
            Box::pin(async move {
                module.import_entries(tx, admitted, request).await.unwrap();
                Ok(())
            })
        })
        .await
        .unwrap();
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
    let mut context = world.context();
    let module = &world.module;
    context
        .transaction_boxed::<_, kit_db::DbError, _>(Cause::operation("account.Test"), |tx| {
            let (admitted, request) = (&admitted, request.clone());
            Box::pin(async move {
                module.set_preferences(tx, admitted, request).await.unwrap();
                Ok(())
            })
        })
        .await
        .unwrap();
}

async fn stage(given: &str) -> World {
    let world = World::new().await;
    world.fakes.state().history = Vec::new();
    for party in [PERSON, COMPANY] {
        world
            .linked(party, WALLET, AccountKind::Wallet, "XAF")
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
        world.bank(1).await;
    }
    if given == "two bank accounts are linked" {
        world.bank(2).await;
    }
    if given == "the link is removed" {
        unlink(&world).await;
    }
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
        fakes
            .movements
            .insert(MOVEMENT.to_owned(), movement(AccountEntryState::Completed));
        fakes.movements.insert(second, movement(state));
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

#[tokio::test]
async fn the_module_passes_the_suite_for_what_is_built() {
    let built: Vec<Operation> = OPERATIONS
        .iter()
        .filter(|o| !LATER.contains(&o.name))
        .cloned()
        .collect();
    let built: &'static [Operation] = built.leak();
    let cases: serde_json::Value = serde_json::from_str(CASES).unwrap();
    let cases: Vec<&serde_json::Value> = cases
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| !LATER.contains(&c["operation"].as_str().unwrap()))
        .collect();
    let cases = serde_json::to_string(&cases).unwrap();
    // Errors that only an operation of a later step gives.
    let later = ["1750", "1751", "1753", "1754", "1756", "1757", "1758"];
    let elsewhere: Vec<_> = <AccountError as kit_contract::ContractError>::codes()
        .into_iter()
        .filter(|code| later.iter().any(|end| code.to_string().ends_with(end)))
        .collect();
    let bench = Built(built);
    let found = kit_contract::suite::run::<_, AccountError>(&bench, built, &cases, &elsewhere);
    assert_eq!(found.await, Vec::<String>::new());
}

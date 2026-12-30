// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use std::collections::BTreeSet;

use api::{Arrival, Forward, Refused, Shown, demand, reachable};
use gateway_sim::suite::request;
use gateway_sim::{Gateway, Make, NOW, at};
use kit_contract::{
    Access, Approval, Assurance, Body, Call, Caller, Channel, Door, Halted, Operation, Principal,
    UuidText, Value,
};
use kit_errors::{Failure, GeneralError};
use kit_request::{Checker, PassFault, Received};
use proofs::Role;

use crate::stage::{CHANGES, READS, Stage, all};

fn role(caller: Caller) -> Option<Role> {
    match caller {
        Caller::Customer => Some(Role::Customer),
        Caller::Agent => Some(Role::Agent),
        Caller::Merchant => Some(Role::Merchant),
        Caller::Business => Some(Role::Business),
        Caller::Partner => Some(Role::Partner),
        _ => None,
    }
}

fn confirms(access: &Access) -> bool {
    let needs = access.needs;
    needs.contains(&Approval::Approve) || needs.contains(&Approval::ApprovePlus)
}

fn content(operation: &Operation) -> Vec<u8> {
    match operation.confirmation {
        "" => b"{}".to_vec(),
        field => format!(r#"{{"{field}":{{}}}}"#).into_bytes(),
    }
}

async fn send(stage: &Stage, make: &Make, level: &str) -> Result<Forward, Refused> {
    let (body, _) = stage.call(make);
    stage.through(&body, level, NOW).await
}

fn code(found: Result<Forward, Refused>) -> Option<GeneralError> {
    found.err().map(|refused| refused.code)
}

/// Sends one reachable operation complete and then without one protection after the other.
async fn each(
    stage: &Stage,
    operation: &'static Operation,
    public: bool,
    make: &mut impl FnMut(Option<Role>) -> Make,
) {
    let name = operation.full_name;
    let rows = operation
        .access
        .iter()
        .filter_map(|a| role(a.caller).map(|r| (a, r)));
    let rows: Vec<_> = rows.collect();
    let first = rows.first().map(|(_, r)| *r);
    let token = first.filter(|_| !public);
    let found = code(send(stage, &make(token), "AL3").await);
    assert_eq!(found, None, "{name}: complete");
    if operation.assurance > Assurance::Al0 {
        let below = if operation.assurance > Assurance::Al1 {
            "AL1"
        } else {
            "AL0"
        };
        let found = code(send(stage, &make(token), below).await);
        assert_eq!(found, Some(GeneralError::AssuranceTooLow), "{name}");
    }
    // Never without a seal: the way of USSD is closed to it.
    let unsealed = stage.bank.inner(&make(token)).write();
    let assertion = stage
        .platform
        .assertion("AL3", request(&unsealed), at(NOW))
        .unwrap();
    let arrival = Arrival::Ussd {
        assertion: &assertion,
        request: request(&unsealed),
    };
    assert!(
        stage.api.decide(arrival, at(NOW)).await.is_err(),
        "{name}: unsealed"
    );
    if public {
        return;
    }
    let found = code(send(stage, &make(None), "AL3").await);
    assert_eq!(
        found,
        Some(GeneralError::NotAuthenticated),
        "{name}: no pass"
    );
    let (access, own) = rows[0];
    if confirms(access) && !operation.confirmation.is_empty() {
        let mut bare = make(Some(own));
        bare.content = b"{}".to_vec();
        let found = code(send(stage, &bare, "AL3").await);
        assert_eq!(found, Some(GeneralError::ApprovalRequired), "{name}");
    }
}

// Verifies: PLT-005, PLT-082.
// Verifies: VER-090.
// Example: PLT-082/a.
#[tokio::test(start_paused = true)]
async fn api_refuses_every_declared_operation_without_one_of_its_protections() {
    let stage = Stage::new();
    let mut nonce = 0;
    let mut carried = 0;
    for operation in all() {
        let name = operation.full_name;
        let mut make = |role: Option<Role>| {
            nonce += 1;
            let mut make = stage.bank.make(name, nonce);
            make.content = content(operation);
            make.token = role.is_some();
            make.role = role.unwrap_or(Role::Customer);
            make
        };
        let public = operation.access.iter().any(|a| a.caller == Caller::Public);
        if !reachable(operation) {
            let found = code(send(&stage, &make(Some(Role::Customer)), "AL3").await);
            assert!(found.is_some(), "{name}");
            continue;
        }
        carried += 1;
        each(&stage, operation, public, &mut make).await;
    }
    assert!(carried > 100, "{carried}");
}

// Verifies: PLT-005, PLT-082.
#[test]
fn a_setting_only_raises_the_level() {
    let operation = *all().iter().find(|o| o.full_name == READS).unwrap();
    let shown = |level| Shown {
        role: Some(Caller::Customer),
        signed_in: true,
        level,
        content: b"{}",
    };
    let low = Err(GeneralError::AssuranceTooLow);
    let at = |level, floor| demand(operation, &shown(level), floor);
    assert_eq!(at(Some(Assurance::Al1), Assurance::Al0), low);
    assert_eq!(at(Some(Assurance::Al2), Assurance::Al0), Ok(()));
    assert_eq!(at(Some(Assurance::Al2), Assurance::Al3), low);
    assert_eq!(at(None, Assurance::Al0), low);
}

fn deficient(operation: &'static Operation, principal: Principal) -> Call {
    let key = UuidText::parse("018f0000-0000-7000-8000-000000000001").unwrap();
    let features = (!operation.feature.is_empty()).then_some(operation.feature);
    Call::new(principal, at(NOW + 60_000))
        .with_key(key)
        .with_features(features)
}

/// The acting part: what it refuses before its module is asked.
async fn acting<D: Door>(stage: &Stage, door: &D, seen: &mut BTreeSet<&'static str>) {
    let cell = stage.bank.cell;
    for operation in door.operations() {
        let name = operation.full_name;
        let customer = operation
            .access
            .iter()
            .find(|a| a.caller == Caller::Customer);
        let public = operation.access.iter().any(|a| a.caller == Caller::Public);
        let Some(access) = customer.filter(|_| !public) else {
            continue;
        };
        let clock = kit_ids::FixedClock::new(at(NOW));
        let random = kit_ids::SeededRandom::new(1);
        let session = kit_contract::Session::proven(
            kit_ids::SessionId::new(&clock, &random),
            kit_ids::PartyId::new(&clock, &random),
            kit_contract::Hash::parse(&"ab".repeat(32)).unwrap(),
        );
        let person = Principal::person(cell, Channel::App, Caller::Customer, session, None);
        let person = person.unwrap().on_device(kit_contract::Device {
            id: kit_ids::DeviceId::new(&clock, &random),
            assurance: Assurance::Al0,
        });
        let nobody = Principal::nobody(cell, Channel::App, Caller::Customer).unwrap();
        let nobody = nobody.on_device(kit_contract::Device {
            id: kit_ids::DeviceId::new(&clock, &random),
            assurance: Assurance::Al3,
        });
        let refused = async |principal: Principal| {
            let call = deficient(operation, principal);
            let body = Body::new(Value::Object(serde_json::Map::new()));
            match door.call(&call, operation.name, body).await {
                Err(Halted::Refused(refused)) => Some(refused.failure.code()),
                _ => None,
            }
        };
        let is = |error: GeneralError| Some(Failure::from(error).code());
        if access.needs != [Approval::None] {
            let found = refused(nobody).await;
            let right = [
                GeneralError::NotAuthenticated,
                GeneralError::ApprovalRequired,
            ];
            assert!(right.into_iter().any(|e| found == is(e)), "{name}: no pass");
        }
        if operation.assurance > Assurance::Al0 {
            let found = refused(person.clone()).await;
            assert_eq!(found, is(GeneralError::AssuranceTooLow), "{name}");
        } else if confirms(access) {
            let found = refused(person.clone()).await;
            assert_eq!(found, is(GeneralError::ApprovalRequired), "{name}");
        }
        seen.insert(name);
    }
}

macro_rules! doors {
    ($stage:expr, $seen:expr, $($module:ident $door:ident $krate:ident $fake:ident,)+) => {
        $({
            let fake = $krate::$fake::new($module::CASES).unwrap();
            acting($stage, &$module::$door(fake), $seen).await;
        })+
    };
}

// Verifies: PLT-005, PLT-082.
#[tokio::test]
async fn the_acting_part_refuses_again() {
    let stage = Stage::new();
    let mut seen = BTreeSet::new();
    doors!(
        &stage,
        &mut seen,
        cards CardDoor cards_fake CardFake,
        configuration ConfigDoor configuration_fake ConfigFake,
        connectors ConnectorDoor connectors_fake ConnectorFake,
        consent ConsentDoor consent_fake ConsentFake,
        guard GuardDoor guard_fake GuardFake,
        identity IdentityDoor identity_fake IdentityFake,
        ledger LedgerDoor ledger_fake LedgerFake,
        messages MessageDoor messages_fake MessageFake,
        migration MigrationDoor migration_fake MigrationFake,
        movement MovementDoor movement_fake MovementFake,
        operations OpsDoor operations_fake OpsFake,
        parties PartyDoor parties_fake PartyFake,
        pin PinDoor pin_fake PinFake,
        reach ReachDoor reach_fake ReachFake,
        reporting ReportDoor reporting_fake ReportFake,
        risk RiskDoor risk_fake RiskFake,
        staff StaffDoor staff_fake StaffFake,
        wallets WalletDoor wallets_fake WalletFake,
    );
    assert!(seen.len() > 100, "{}", seen.len());
}

// Verifies: PRF-016, ARC-087.
#[tokio::test(start_paused = true)]
async fn a_taken_over_api_cannot_use_a_pass_for_another_operation() {
    let stage = Stage::new();
    let forward = stage.send(&stage.bank.make(READS, 1)).await.unwrap();
    let registers = stage.bank.registers();
    let keys = stage.bank.token_keys();
    let other = *all().iter().find(|o| o.full_name == CHANGES).unwrap();
    for (operation, part, expected) in [
        (forward.operation, "engine", None),
        (other, "engine", Some(PassFault::Operation)),
    ] {
        let setup = stage.bank.setup(part);
        let checker = Checker {
            setup: &setup,
            keys: &keys,
            registers: registers.as_ref(),
        };
        let received = Received {
            pass: &forward.inner.pass,
            operation,
            content: &forward.inner.content,
            edge: None,
            assertion: None,
        };
        assert_eq!(checker.check(&received, at(NOW)).err(), expected);
    }
}

// Verifies: ARC-087.
#[tokio::test(start_paused = true)]
async fn the_block_alone_takes_a_pass_of_a_phone_key_without_a_token() {
    let stage = Stage::new();
    let call = |op: &str, nonce: u64, signed_for: &str| {
        let make = stage.bank.make(op, nonce);
        let mut inner = stage.bank.inner(&make);
        let content = api::base64url(proofs::Hash::of(&make.content).as_bytes());
        let iat = proofs::Instant::from_millis(u64::try_from(NOW).unwrap()).unwrap();
        let iat = proofs::Word::write(&iat);
        let nonce = api::base64url(&[u8::try_from(nonce).unwrap(); 16]);
        let bytes = kit_request::signed_bytes("", signed_for, &content, &iat, &nonce).unwrap();
        let key = api::base64url(&stage.bank.phone.public());
        let signature = api::base64url(&stage.bank.phone.sign(&bytes));
        inner.pass = format!(
            r#"{{"bh":"{content}","iat":"{iat}","key":"{key}","nonce":"{nonce}","op":"{op}","sig":"{signature}"}}"#
        )
        .into_bytes();
        let channel = stage.document.key(api::Purpose::Channel, at(NOW)).unwrap();
        gateway_sim::seal(&channel.public, &stage.bank.cell.to_string(), &inner).0
    };
    let block = "identity.BlockAccess";
    let found = stage.through(&call(block, 1, block), "AL2", NOW).await;
    assert!(found.is_ok(), "{:?}", found.err());
    let forged = stage.through(&call(block, 2, CHANGES), "AL2", NOW).await;
    assert_eq!(
        forged.err().map(|r| r.code),
        Some(GeneralError::NotAuthenticated)
    );
    let other = stage.through(&call(CHANGES, 3, CHANGES), "AL2", NOW).await;
    assert_eq!(
        other.err().map(|r| r.code),
        Some(GeneralError::NotAuthenticated)
    );
}

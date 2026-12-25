// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The decision, case by case.

#![allow(clippy::unwrap_used, reason = "a test may stop")]

use kit_ids::WalletId;
use kit_money::{Currency, Money};

use super::{Member, Touches, relation_code};
use crate::rights::PAIRS;
use kit_contract::Operation;

use crate::{BusinessAction, BusinessRight, BusinessRightService, OPERATIONS};

const WALLET: &str = "wal_01jv000000e00800000000000a";
const OTHER: &str = "wal_01jv000000e00800000000000g";

fn money(units: i64) -> Money {
    Money::new(Currency::parse("XAF").unwrap(), units)
}

fn member(actions: Vec<BusinessAction>, service: BusinessRightService) -> Member {
    Member {
        account: "biz".to_owned(),
        account_state: "active".to_owned(),
        wallets: vec![WALLET.to_owned()],
        state: "active".to_owned(),
        owner: false,
        administer: false,
        external: false,
        technical: false,
        rights: vec![BusinessRight {
            service,
            actions,
            wallet_scope: vec![WalletId::parse(WALLET).unwrap()],
            all_accounts: false,
            max_amount: Some(money(1000)),
        }],
    }
}

fn payments() -> Member {
    member(vec![BusinessAction::Create], BusinessRightService::Payments)
}

fn may(member: &Member, name: &str, wallet: Option<&str>, amount: Option<Money>) -> bool {
    member.may(&[name], true, Touches { wallet, amount })
}

// Verifies: BUS-002.
#[test]
fn a_right_holds_for_its_service_action_account_and_amount_only() {
    let user = payments();
    let create = "company.payments.create";
    assert!(may(&user, create, Some(WALLET), Some(money(1000))));
    assert!(!may(&user, create, Some(WALLET), Some(money(1001))));
    assert!(!may(&user, create, Some(OTHER), Some(money(1))));
    let other = Money::new(Currency::parse("ETB").unwrap(), 1);
    assert!(!may(&user, create, Some(WALLET), Some(other)));
    for name in [
        "company.payments.approve",
        "company.files.create",
        "company.manage",
        "company.owner",
        "company.debits",
        "company.unknown",
        "wallet.business.view",
    ] {
        assert!(!may(&user, name, None, None), "{name}");
    }
    assert!(may(&user, "company.user", None, None));
}

// Verifies: BUS-002, BUS-006.
#[test]
fn state_and_kind_of_the_user_and_the_company_come_first() {
    for state in ["", "invited", "suspended", "removed", "expired"] {
        let mut user = payments();
        state.clone_into(&mut user.state);
        assert!(!may(&user, "company.user", None, None), "{state}");
    }
    let mut suspended = payments();
    "suspended".clone_into(&mut suspended.account_state);
    assert!(!may(&suspended, "company.user", None, None));
    assert!(suspended.may(&["company.user"], false, Touches::default()));
    "closed".clone_into(&mut suspended.account_state);
    assert!(!suspended.may(&["company.user"], false, Touches::default()));
    let mut outside = payments();
    outside.external = true;
    outside.administer = true;
    assert!(!may(&outside, "company.payments.create", None, None));
    assert!(!may(&outside, "company.manage", None, None));
}

// Verifies: BUS-101.
#[test]
fn software_never_approves_or_administers() {
    let mut software = member(
        vec![BusinessAction::Create, BusinessAction::Approve],
        BusinessRightService::Payments,
    );
    software.technical = true;
    software.administer = true;
    software.owner = true;
    assert!(may(&software, "company.payments.create", None, None));
    for name in [
        "company.payments.approve",
        "company.manage",
        "company.owner",
    ] {
        assert!(!may(&software, name, None, None), "{name}");
    }
    let unsaid = Member::read(r#"{"state":"active","account_state":"active","administer":true}"#);
    assert!(unsaid.is_ok_and(|m| !may(&m, "company.manage", None, None)));
}

// Verifies: BUS-002.
#[test]
fn who_approves_salaries_must_see_them() {
    let approve = "company.salary.approve";
    let blind = member(vec![BusinessAction::Approve], BusinessRightService::Salary);
    assert!(!may(&blind, approve, None, None));
    let seeing = member(
        vec![BusinessAction::View, BusinessAction::Approve],
        BusinessRightService::Salary,
    );
    assert!(may(&seeing, approve, None, None));
}

// Verifies: BUS-019.
#[test]
fn every_right_that_opens_an_operation_can_be_given_or_belongs_to_a_relation() {
    let special = [
        "company.user",
        "company.manage",
        "company.owner",
        "company.debits",
    ];
    for name in OPERATIONS.iter().flat_map(Operation::of_others) {
        let pair = name
            .strip_prefix("company.")
            .and_then(|rest| rest.split_once('.'));
        let given = pair.is_some_and(|(service, action)| {
            PAIRS
                .iter()
                .any(|(s, actions)| *s == service && actions.contains(&action))
        });
        assert!(given || special.contains(&name), "{name}");
    }
    assert_eq!(relation_code(&["company.manage", "company.user"]), "manage");
    assert_eq!(relation_code(&["company.payments.approve"]), "approve");
    assert_eq!(relation_code(&["company.payments.view"]), "view");
}

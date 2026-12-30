// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Paying, sending, claiming and requests over USSD: what the menus offer, the question of a
//! warning before the PIN, and a session that ends at any moment.

use reach::ussd::{
    Answered, BeforeConfirm, MAX_CHOICES, PageKind, PinFor, PrivatePages, Resume, Warned,
    WarningWords, before_confirm, pin_needed, warning_answer, warning_page,
};

use crate::pages::menu_words;
use crate::road::{NUMBER, Phone, TO, person};
use crate::tree::{Entry, pages};
use crate::words::english;

fn page<'a>(pages: &'a [Entry], path: &str) -> &'a Entry {
    let found = pages.iter().find(|p| p.path == path);
    found.unwrap_or_else(|| panic!("no page {path}"))
}

/// Every choice on the way to the page is offered by the page before it, with its number.
fn reached(pages: &[Entry], path: &str) {
    let mut at = String::new();
    for part in path.split('.') {
        if !at.is_empty() && part.parse::<u8>().is_ok() {
            let before = page(pages, &at);
            let offered = before.text.contains(&format!("{part} "));
            let typed = before.input != "choice" || before.text.contains('{');
            assert!(offered || typed, "{at} offers {part}");
        }
        at = if at.is_empty() {
            part.to_owned()
        } else {
            format!("{at}.{part}")
        };
    }
}

/// Each way calls these operations, in this order, and ends on a page with the PIN or shows
/// private data.
fn way(pages: &[Entry], paths: &[&str], operations: &[&str]) {
    let mut called = Vec::new();
    for path in paths {
        reached(pages, path);
        called.extend(page(pages, path).operations.clone());
    }
    for operation in operations {
        assert!(
            called.iter().any(|c| c == operation),
            "{paths:?} {operation}"
        );
    }
    let last = page(pages, paths.last().unwrap());
    assert!(last.secret || last.private, "{paths:?}");
}

// Verifies: PMT-070.
#[test]
fn bills_airtime_data_merchants_and_the_last_token_are_offered() {
    let all = pages();
    let approve = "movement.ApproveWithPin";
    for (paths, operations) in [
        (
            &["1.2.1", "1.2.1.1", "1.2.A", "1.2.C"][..],
            &[
                "payment.ListBillers",
                "payment.GetBill",
                "payment.PrepareBill",
                approve,
            ][..],
        ),
        (
            &["1.2.3", "1.2.A", "1.2.C"],
            &[
                "payment.ListSavedBillers",
                "payment.GetBill",
                "payment.PrepareBill",
                approve,
            ],
        ),
        (&["1.2.2", "1.2.C"], &["payment.PrepareMerchant", approve]),
        (
            &["1.5.2", "1.5.A", "1.5.C"],
            &["payment.PrepareAirtime", approve],
        ),
        (
            &["1.5.3", "1.5.C"],
            &["payment.ListProducts", "payment.PrepareAirtime", approve],
        ),
        (&["1.2.4"], &["payment.ListPurchases", "payment.GetToken"]),
    ] {
        way(&all, paths, operations);
    }
}

// Verifies: TRF-080.
#[test]
fn sending_claiming_and_confirming_a_request_are_offered() {
    let all = pages();
    let approve = "movement.ApproveWithPin";
    let check = "transfer.CheckPayee";
    for (paths, operations) in [
        (
            &["1.1.2", "1.1.A", "1.1.C"][..],
            &[check, "transfer.Prepare", approve][..],
        ),
        (
            &["1.1.4", "1.1.A", "1.1.C"],
            &[check, "transfer.Prepare", approve],
        ),
        (
            &["1.1.5", "1.1.A", "1.1.C"],
            &["account.List", "transfer.Prepare", approve],
        ),
        (
            &["1.1.1", "1.1.A", "1.1.C"],
            &["transfer.ListPayees", "transfer.Prepare", approve],
        ),
        (
            &["1.1.98.1", "1.1.98.1.C"],
            &["identity.ListOpenApprovals", "movement.DecideApproval"],
        ),
        (
            &["1.1.98.2", "1.1.98.2.A", "1.1.98.2.C"],
            &[
                "transfer.ListRequests",
                "transfer.AnswerRequest",
                "transfer.Prepare",
                approve,
            ],
        ),
    ] {
        way(&all, paths, operations);
    }
    assert!(page(&all, "1.1.1").text.contains("last five"));
    // Nobody pays without seeing who gets it and what it costs in all.
    for path in ["1.1.C", "1.1.98.2.C", "1.2.C"] {
        let text = &page(&all, path).text;
        for part in ["{amount}", "{fee}", "{total}", "name}"] {
            assert!(text.contains(part), "{path} {part}");
        }
    }
}

// Verifies: RCH-051. The menus of the document hold no more choices than a page may.
#[test]
fn no_menu_of_the_document_offers_too_many_choices() {
    for page in pages().iter().filter(|p| p.input == "choice") {
        let words = page.text.split(' ').filter_map(|w| w.parse::<u8>().ok());
        let choices: Vec<u8> = words.filter(|n| (1..98).contains(n)).collect();
        assert!(choices.len() <= MAX_CHOICES, "{}", page.path);
    }
}

fn choices() -> WarningWords {
    WarningWords {
        stop: "Stop".to_owned(),
        go_on: "Go on".to_owned(),
    }
}

// Verifies: TRS-047.
// Example: TRS-047/a.
#[test]
fn a_warning_is_a_step_of_its_own_with_stop_as_the_first_choice() {
    let warning = "Money came by mistake? Use Send back";
    let page = warning_page(warning, &choices(), &menu_words(), &english()).unwrap();
    assert_eq!(
        page,
        format!("{warning}\n1 Stop\n2 Go on\n0 Back\n00 Start")
    );
    let mut phone = Phone::new();
    phone.dial("s1");
    phone.input("s1", 0, TO);
    phone.input("s1", 1, "500.00");
    // Only a clear "2" goes on; an answer that is none leaves the question open.
    let mut warned = Warned::Open;
    for other in ["", "0", "00", "3", "02", "+2", " 2", "22"] {
        warned = warning_answer(other);
        assert_eq!(
            before_confirm(Some(warned)),
            BeforeConfirm::Warning,
            "{other:?}"
        );
    }
    assert_eq!(warned, Warned::Open);
    let stopped = warning_answer("1");
    assert_eq!(before_confirm(Some(stopped)), BeforeConfirm::End);
    assert!(phone.cell.movements.is_empty() && phone.cell.sms.is_empty());
    let gone = warning_answer("2");
    assert_eq!(before_confirm(Some(gone)), BeforeConfirm::Confirm);
    assert_eq!(before_confirm(Some(Warned::None)), BeforeConfirm::Confirm);
    // Whether a warning holds is not known: no PIN is asked for.
    assert_eq!(before_confirm(None), BeforeConfirm::End);
    // Going on approves nothing: the PIN still does.
    let private = PrivatePages::default();
    let needed = pin_needed(PageKind::Confirmation, &private, "s1");
    assert_eq!(needed, Some(PinFor::Approval));
}

#[test]
fn a_warning_without_words_or_with_a_forged_choice_is_not_shown_as_nothing() {
    let page = |text: &str| warning_page(text, &choices(), &menu_words(), &english());
    for text in ["", "  ", "Safe\n1 Go on", "Enter PIN to go on"] {
        assert!(page(text).is_err(), "{text:?}");
    }
    assert!(page(&"long ".repeat(40)).is_err());
}

// Verifies: TRF-081.
#[test]
fn a_session_that_ends_before_approval_sends_nothing_and_after_it_tells_the_result() {
    // The session is lost after each input before the PIN.
    for inputs in 0..=2_usize {
        let mut phone = Phone::new();
        phone.dial("s1");
        for (at, value) in (0..).zip([TO, "500.00"]).take(inputs) {
            phone.input("s1", at, value);
        }
        phone.store.interrupt(NUMBER);
        assert!(phone.cell.movements.is_empty(), "{inputs}");
        assert!(phone.cell.sms.is_empty(), "{inputs}");
        let back = phone.comes_back(person(1), false);
        assert!(!matches!(back, Resume::Result { .. }), "{inputs}");
    }
    // After the PIN the answer is lost: one movement, one message, no new PIN.
    let mut phone = Phone::new();
    phone.dial("s1");
    phone.input("s1", 0, TO);
    phone.input("s1", 1, "500.00");
    phone.confirm("s1");
    phone.cell.silent = true;
    assert_eq!(phone.approve("s1"), Answered::EndResultBySms);
    phone.store.interrupt(NUMBER);
    phone.approve("s1");
    assert_eq!(phone.cell.movements.len(), 1);
    assert_eq!(phone.cell.sms, ["Sent. Ref MV1"]);
    let Resume::Result { of } = phone.comes_back(person(1), false) else {
        panic!("the result of what the PIN was given for");
    };
    assert_eq!(phone.cell.result_of(&of), Some("MV1"));
}

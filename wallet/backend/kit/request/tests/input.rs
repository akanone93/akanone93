// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Input, output, pages, deadlines, holders, and the handler in both forms.
#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing
)]

use std::future::{Future, ready};
use std::time::Duration;

use kit_contract::shared::queue::{self, QueueDoor, QueueFake};
use kit_contract::suite::Bench;
use kit_contract::{Body, Call, Caller, Door, Halted, Object, Operation, Principal, Value};
use kit_errors::{Class, GeneralError};
use kit_ids::{CellId, FixedClock, Instant, SeededRandom};
use kit_request::{Holder, Visible, deadline, found, output, page, page_size, read_body, serve};

fn now() -> Instant {
    Instant::from_unix_millis(1_900_000_000_000).unwrap()
}

// Verifies: SCR-050, SCR-055.
#[test]
fn a_body_that_is_too_large_too_deep_too_wide_or_twice_named_is_refused() {
    assert!(read_body(br#"{"a":{"b":[1,"}{"]},"c":"\"a\":"}"#, 100).is_ok());
    let deep = format!("{{\"a\":{}{}}}", "[".repeat(40), "]".repeat(40));
    let wide = format!("{{\"a\":[{}0]}}", "0,".repeat(20_000));
    let refused = GeneralError::InvalidRequest { field: "request" };
    for wrong in [
        deep.as_str(),
        &wide,
        r#"{"a":1,"a":2}"#,
        r#"{"a":1,"\u0061":2}"#,
        "[]",
        "{",
        "{}}",
        r#"{"a":"#,
        "",
    ] {
        let found = read_body(wrong.as_bytes(), 1 << 20);
        assert_eq!(found.err(), Some(refused), "{wrong:.40}");
    }
    assert!(read_body(b"{\"a\":1}", 6).is_err());
}

// Verifies: SCR-050, SCR-055. A name that comes twice is found behind every way of writing, and
// equal values are no equal names.
#[test]
fn no_way_of_writing_hides_a_name_that_comes_twice() {
    let read = |text: &str| read_body(text.as_bytes(), 1000).is_ok();
    for hidden in [
        r#"{"a":1,"a":2}"#,
        r#"{"a":1,"\u0061":2}"#,
        r#"{"a":"\\","a":2}"#,
        r#"{"a":"\"","a":2}"#,
        r#"{"a":"\\\"}","a":2}"#,
        r#"{"a":"{","a" :2}"#,
        r#"{"b":[{"a":1,"a":2}]}"#,
        r#"{"a":{"b":1},"a":2}"#,
    ] {
        assert!(!read(hidden), "{hidden}");
    }
    for plain in [
        r#"{"a":"x","b":"x"}"#,
        r#"{"a":"a","b":["a","a"]}"#,
        r#"{"a":"\"a\":1,\"a\":2"}"#,
        r#"{"a":{"b":1},"b":{"a":1}}"#,
    ] {
        assert!(read(plain), "{plain}");
    }
}

// Verifies: SCR-050, SCR-055. Each bound is the last that is accepted.
#[test]
fn size_depth_and_number_of_parts_hold_to_the_last_one() {
    let read = |text: &str, most| read_body(text.as_bytes(), most).is_ok();
    assert!(read(r#"{"a":1}"#, 7) && !read(r#"{"a":1}"#, 6));
    let deep = |n: usize| format!(r#"{{"a":{}{}}}"#, "[".repeat(n), "]".repeat(n));
    assert!(read(&deep(31), 1000) && !read(&deep(32), 1000));
    // Lists beside each other are not deeper, however many there are.
    let beside = |n: usize| format!(r#"{{"a":[{}]}}"#, vec!["[]"; n].join(","));
    assert!(read(&beside(40), 1000));
    // The object, the list, and for n numbers n - 1 commas.
    let wide = |n: usize| format!(r#"{{"a":[{}]}}"#, vec!["1"; n].join(","));
    assert!(read(&wide(9_999), 100_000) && !read(&wide(10_000), 100_000));
}

// Verifies: ARC-032, ARC-033.
#[test]
fn pages_and_deadlines_are_bounded() {
    assert_eq!(page_size(None), Ok(100));
    assert_eq!(page_size(Some(100)), Ok(100));
    assert!(page_size(Some(0)).is_err() && page_size(Some(101)).is_err());
    assert_eq!(page(vec![1, 2, 3], 2), (vec![1, 2], true));
    assert_eq!(page(vec![1, 2], 2), (vec![1, 2], false));
    assert_eq!(page((0..200).collect(), 500).0.len(), 100);
    let default = Duration::from_secs(10);
    let end = |asked| deadline(asked, default, now()).unix_millis() - now().unix_millis();
    assert_eq!(end(None), 10_000);
    assert_eq!(end(Some(Duration::from_secs(2))), 2_000);
    assert_eq!(end(Some(Duration::from_secs(3600))), 60_000);
}

// Verifies: SCR-051, SCR-052.
#[test]
fn a_holder_comes_from_the_principal_and_fields_from_the_kind_of_caller() {
    let clock = FixedClock::new(now());
    let cell = CellId::new(&clock, &SeededRandom::new(1));
    let public = Principal::public(cell, kit_contract::Channel::App);
    assert_eq!(Holder::of(&public), Err(GeneralError::NotAuthenticated));
    assert_eq!(found::<u8>(None), Err(GeneralError::NotFound));
    let visible = Visible(&[(Caller::Customer, &["amount"])]);
    let mut object = Object::new();
    object.insert("amount".into(), Value::from("1"));
    assert!(visible.settable(Caller::Customer, &object).is_ok());
    assert!(visible.settable(Caller::Agent, &object).is_err());
    object.insert("fee_waived".into(), Value::from(true));
    assert!(visible.settable(Caller::Customer, &object).is_err());
    visible.keep(Caller::Customer, &mut object);
    assert_eq!(object.keys().collect::<Vec<_>>(), ["amount"]);
}

// Verifies: SCR-053. Example: SCR-053/a.
#[test]
fn a_value_is_encoded_for_the_place_where_it_is_written() {
    let attack = "<img src=x onerror=alert(1)>\"'&";
    let page = output::html(attack);
    assert!(!page.contains(['<', '>', '"', '\'']), "{page}");
    assert_eq!(output::xml("a<b"), "a&lt;b");
    for formula in ["=1+1", "+1", "-1", "@a", "\t=1", "＝1", " =1"] {
        assert!(output::csv_cell(formula).starts_with("\"'"), "{formula}");
    }
    assert_eq!(output::csv_cell("a\"b"), "\"a\"\"b\"");
    assert!(!output::log_line("a\nb\u{1b}[2J").contains(['\n', '\u{1b}']));
    assert_eq!(output::url_part("a b/?&=é"), "a%20b%2F%3F%26%3D%C3%A9");
    assert_eq!(output::message("a\u{202e}b\u{7}"), "ab");
}

/// The same module behind bytes, as between two programs.
struct Wired(QueueDoor<QueueFake>);

impl Door for Wired {
    fn operations(&self) -> &'static [Operation] {
        self.0.operations()
    }

    fn call(
        &self,
        call: &Call,
        operation: &str,
        request: Body,
    ) -> impl Future<Output = Result<Body, Halted>> + Send {
        let bytes = request.into_value().to_string().into_bytes();
        async move {
            let request = read_body(&bytes, 1 << 20)?;
            self.0.call(call, operation, request).await
        }
    }
}

struct Direct;
struct Between;

macro_rules! bench {
    ($bench:ident, $door:ty, $make:expr) => {
        impl Bench for $bench {
            type Door = $door;

            fn stage(&self, given: &str) -> impl Future<Output = Self::Door> + Send {
                let inner = QueueDoor(QueueFake::samples(given).unwrap());
                ready($make(inner))
            }

            fn effects(&self, door: &Self::Door) -> impl Future<Output = usize> + Send {
                ready(effects(door))
            }
        }
    };
}

trait Counted {
    fn count(&self) -> usize;
}

impl Counted for QueueDoor<QueueFake> {
    fn count(&self) -> usize {
        self.0.effects()
    }
}

impl Counted for Wired {
    fn count(&self) -> usize {
        self.0.0.effects()
    }
}

fn effects(door: &impl Counted) -> usize {
    door.count()
}

bench!(Direct, QueueDoor<QueueFake>, |fake| fake);
bench!(Between, Wired, Wired);

// Verifies: ARC-009.
#[tokio::test]
async fn a_module_behaves_the_same_in_one_program_and_between_two() {
    let none: Vec<String> = Vec::new();
    assert_eq!(queue::suite(&Direct).await, none);
    assert_eq!(queue::suite(&Between).await, none);
}

// Verifies: ARC-005, ARC-031.
#[tokio::test]
async fn every_failure_leaves_in_the_form_of_the_contract() {
    let faked = Direct.stage("").await;
    let clock = FixedClock::new(now());
    let cell = CellId::new(&clock, &SeededRandom::new(1));
    let public = Principal::public(cell, kit_contract::Channel::App);
    let request_call = Call::new(public, now());
    for (operation, request, class, code) in [
        ("Put", "{", Class::InvalidArgument, "WLT-0002"),
        ("Nothing", "{}", Class::NotFound, "WLT-0004"),
        ("Put", "{}", Class::PermissionDenied, "WLT-0005"),
    ] {
        let reply = serve(
            &faked,
            &request_call,
            operation,
            request.as_bytes(),
            100,
            "t-1",
        )
        .await;
        assert_eq!(reply.class, Some(class), "{operation} {request}");
        let body: Value = serde_json::from_slice(&reply.body).unwrap();
        assert_eq!(body["code"], code);
        assert_eq!(body["trace_id"], "t-1");
    }
    assert_eq!(faked.count(), 0);
}

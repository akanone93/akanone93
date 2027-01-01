// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! An origin for browsers: what its pages may ask, and what nobody else may.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::disallowed_methods,
    reason = "a test fails loudly"
)]

use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use gateway_sim::{Acting, Bank, Make, NOW, at};
use hyper::header::{HeaderName, HeaderValue};
use hyper::{HeaderMap, Method};
use kit_contract::{Channel, Module};
use kit_edge::onward::Onward;
use kit_edge::pages::Pages;
use kit_edge::routes::{Routes, operations};
use kit_edge::setup::floods;
use kit_edge::site::Site;
use kit_ids::FixedClock;
use kit_request::{EdgePart, Followed, ListKeys, ListOwner, Part, make_list};
use kit_wire::public::{Arrived, Handler as _, Reply};

const ORIGIN: &str = "https://business.bank.test";
const PATH: &str = "/wallet.v1.SavingsService/ListGoals";
const READS: &str = "payment.ListBillers";

fn base16(bytes: &[u8]) -> String {
    let nibbles = bytes.iter().flat_map(|byte| [byte >> 4, byte & 15]);
    nibbles
        .map(|nibble| char::from_digit(u32::from(nibble), 16).unwrap())
        .collect()
}

fn folder(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&folder).unwrap();
    let mut list = String::new();
    for (path, content) in files {
        std::fs::write(folder.join(path), content).unwrap();
        let hash = digest(&SHA256, content);
        let hash = base16(hash.as_ref());
        list.extend([hash.as_str(), " ", path, "\n"]);
    }
    std::fs::write(folder.join("files"), list).unwrap();
    folder
}

struct Stage {
    bank: Bank,
    site: Site,
    acting: Acting,
}

impl Stage {
    async fn new(name: &str) -> Self {
        let bank = Bank::new();
        let setup = bank.setup("business");
        let home = setup.home;
        let part = Part::home(Module::Payments).unwrap();
        let acting = Acting::start(home, part, Some((200, "{}"))).await;
        let signs = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap();
        let keys = ListKeys {
            identity: Some(signs.public_key().as_ref().to_vec()),
            staff: None,
        };
        let clock = Arc::new(FixedClock::new(at(NOW)));
        let (owner, tokens) = (ListOwner::Identity, vec![bank.token_public()]);
        let copy = Followed::new(setup.clone(), owner, keys, tokens, clock).unwrap();
        let sign = |bytes: &[u8]| {
            let signature = signs.sign(&SystemRandom::new(), bytes).ok()?;
            Some(signature.as_ref().to_vec())
        };
        let list = make_list(owner, home, 1, at(NOW), &[], &sign).unwrap();
        copy.take(&list).unwrap();
        let text = format!("{} {}", part.name(), acting.address);
        let edge = EdgePart::Business;
        let pages = folder(name, &[("index.html", b"<html>"), ("a.js", b"1")]);
        let site = Site {
            origin: ORIGIN.to_owned(),
            pages: Pages::read(&pages, "https://files.bank.test").unwrap(),
            channel: Channel::Business,
            operations: operations(edge),
            setup,
            copy: Arc::new(copy),
            onward: Onward {
                routes: Routes::read(edge, "x", &text).unwrap(),
                home,
                source: acting.source.clone(),
                network: aws_lc_rs::hmac::Key::new(aws_lc_rs::hmac::HMAC_SHA256, &[7; 32]),
            },
            floods: floods().unwrap(),
            most: 1_000,
        };
        Self { bank, site, acting }
    }

    fn make(&self, nonce: u64) -> Make {
        let mut make = self.bank.make(READS, nonce);
        make.channel = proofs::Channel::Business;
        make
    }

    /// The headers of a page of this origin.
    fn headers(&self, make: &Make) -> Vec<(&'static str, String)> {
        vec![
            ("host", "business.bank.test".to_owned()),
            ("origin", ORIGIN.to_owned()),
            ("sec-fetch-site", "same-origin".to_owned()),
            ("content-type", "application/json".to_owned()),
            (
                "wallet-pass",
                String::from_utf8(self.bank.pass(make)).unwrap(),
            ),
        ]
    }

    async fn ask(&self, method: Method, path: &str, headers: &[(&'static str, String)]) -> Reply {
        let mut map = HeaderMap::new();
        for (name, value) in headers {
            let value = HeaderValue::from_str(value).unwrap();
            map.append(HeaderName::from_static(name), value);
        }
        let arrived = Arrived {
            from: IpAddr::V4(Ipv4Addr::new(203, 0, 113, 9)),
            at: at(NOW),
            method,
            path: path.to_owned(),
            query: None,
            headers: map,
            body: b"{}".to_vec().into(),
        };
        self.site.answer(arrived).await
    }
}

const BILLERS: &str = "/wallet.v1.PaymentService/ListBillers";

// Verifies: SCR-071.
#[tokio::test]
async fn a_signed_call_of_an_own_page_reaches_the_part_that_acts() {
    let stage = Stage::new("signed").await;
    let mut headers = stage.headers(&stage.make(1));
    headers.push(("cookie", "session=1".to_owned()));
    headers.push(("wallet-network", "0".repeat(64)));
    headers.push(("wallet-module", "payments".to_owned()));
    headers.push(("wallet-assertion", "x".to_owned()));
    let answer = stage.ask(Method::POST, BILLERS, &headers).await;
    let text = String::from_utf8(answer.body).unwrap();
    assert_eq!((answer.status, text.as_str()), (200, "{}"));
    let seen = stage.acting.take();
    let [one] = seen.as_slice() else {
        panic!("{} calls", seen.len());
    };
    assert_eq!(one.path, BILLERS);
    // Nothing that only the cell may say comes from a browser.
    let network = one.header("wallet-network").unwrap();
    assert!(network.len() == 64 && network != "0".repeat(64));
    for foreign in ["cookie", "wallet-module", "wallet-assertion"] {
        assert_eq!(one.header(foreign), None, "{foreign}");
    }
}

// Verifies: SCR-071.
#[tokio::test]
async fn another_origin_a_cookie_alone_and_a_changed_call_are_refused() {
    let stage = Stage::new("refused").await;
    let good = stage.headers(&stage.make(1));
    let with = |name: &str, value: Option<&str>| {
        let others = good.iter().filter(|(known, _)| *known != name);
        let mut all: Vec<(&'static str, String)> = others.cloned().collect();
        if let Some(value) = value {
            let name = good.iter().find(|(known, _)| *known == name).unwrap().0;
            all.push((name, value.to_owned()));
        }
        all
    };
    let app = stage.bank.make(READS, 2);
    let mut old = stage.make(3);
    old.made = NOW - 120_000;
    let mut other = stage.make(4);
    other.op = "payment.GetBill".to_owned();
    let mut content = stage.make(5);
    content.content = b"{\"a\":1}".to_vec();
    let twice = [good.clone(), vec![("origin", ORIGIN.to_owned())]].concat();
    for (why, headers, status) in [
        ("no origin", with("origin", None), 403),
        ("origin", with("origin", Some("https://evil.test")), 403),
        ("null", with("origin", Some("null")), 403),
        ("host", with("host", Some("evil.test")), 403),
        ("site", with("sec-fetch-site", Some("same-site")), 403),
        ("two origins", twice, 403),
        ("form", with("content-type", Some("text/plain")), 400),
        ("no pass", with("wallet-pass", None), 401),
        ("empty pass", with("wallet-pass", Some("{}")), 401),
        ("session of the app", stage.headers(&app), 401),
        ("old", stage.headers(&old), 401),
        ("other operation", stage.headers(&other), 401),
        ("other content", stage.headers(&content), 401),
    ] {
        let answer = stage.ask(Method::POST, BILLERS, &headers).await;
        assert_eq!(answer.status, status, "{why}");
    }
    // What this origin does not reach is not there at all.
    for path in ["/wallet.v1.StaffService/BeginSignIn", PATH, "/x", "/"] {
        assert_eq!(stage.site.most(&Method::POST, path), None, "{path}");
    }
    assert!(stage.acting.take().is_empty());
}

// Verifies: SCR-070.
#[tokio::test]
async fn pages_carry_the_policy_and_only_listed_files_are_served() {
    let stage = Stage::new("pages").await;
    let first = stage.ask(Method::GET, "/", &[]).await;
    assert_eq!((first.status, first.body.as_slice()), (200, &b"<html>"[..]));
    let header = |name: &str| {
        let mut all = first.headers.iter();
        all.find(|(known, _)| known == name).unwrap().1.clone()
    };
    let policy = header("content-security-policy");
    for part in [
        "default-src 'none'",
        "script-src 'self';",
        "img-src 'self' https://files.bank.test;",
        "frame-ancestors 'none'",
        "require-trusted-types-for 'script'",
    ] {
        assert!(policy.contains(part), "{part}");
    }
    assert!(!policy.contains("unsafe"));
    assert!(header("integrity-policy").contains("script"));
    for path in ["/files", "/../files", "/b.js", "/a.js/", "//a.js"] {
        let answer = stage.ask(Method::GET, path, &[]).await;
        assert_eq!(answer.status, 404, "{path}");
    }
}

#[test]
fn a_page_that_differs_from_its_hash_keeps_the_origin_closed() {
    let pages: [(&str, &[u8]); 2] = [("index.html", b"<html>"), ("b.js", b"1")];
    let good = folder("whole", &pages);
    assert!(Pages::read(&good, "").is_some());
    for origin in [
        "http://a.test",
        "https://a.test/x",
        "https://",
        "https://a b",
    ] {
        assert!(Pages::read(&good, origin).is_none(), "{origin}");
    }
    let changed = folder("changed", &pages);
    std::fs::write(changed.join("b.js"), b"2").unwrap();
    assert!(Pages::read(&changed, "").is_none());
    let unknown = folder("unknown", &[pages[0], ("b.exe", b"1")]);
    assert!(Pages::read(&unknown, "").is_none());
    let missing = folder("missing", &[("a.js", b"1")]);
    assert!(Pages::read(&missing, "").is_none());
    let hash = "0".repeat(64);
    std::fs::write(good.join("files"), format!("{hash} ../index.html\n")).unwrap();
    assert!(Pages::read(&good, "").is_none());
}

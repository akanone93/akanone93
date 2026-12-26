// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Sign-in to the console, the copy of the staff key list and the pages (SAF-064 to 066).

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair as _};
use proofs::{Effect, Hash, Instant, Object, StaffContent, StaffKind, Value};
use wallet_verify::Fault;
use wallet_watch::{Assertion, By, Page, Settings, Site, StaffList, Staffed};

use crate::support::{Signed, World, signature, uuid, w};

const SITE: Site<'static> = Site {
    origin: "https://console.watch.test",
    id: "console.watch.test",
};
const OLD: u64 = 1_000;

struct List(u64, fn(&Keys) -> Vec<Staffed>, Keys);

impl StaffList for List {
    fn checked(&self) -> Result<(Vec<Staffed>, u64), Fault> {
        Ok(((self.1)(&self.2), self.0))
    }
}

#[derive(Clone)]
struct Keys(Vec<Vec<u8>>);

/// A security key: the credential is its name.
struct Token(EcdsaKeyPair, &'static str, u32);

impl Token {
    fn new(name: &'static str) -> Self {
        Self(
            EcdsaKeyPair::generate(&ECDSA_P256_SHA256_ASN1_SIGNING).unwrap(),
            name,
            0,
        )
    }
    fn public(&self) -> Vec<u8> {
        self.0.public_key().as_ref().to_vec()
    }
    /// Client data, authenticator data and signature for a challenge.
    fn answer(&self, origin: &str, site: &str, challenge: &[u8; 32], flags: u8) -> [Vec<u8>; 3] {
        const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let bits: Vec<u8> = challenge
            .iter()
            .flat_map(|b| (0..8).rev().map(move |i| b >> i & 1))
            .collect();
        let named: String = bits
            .chunks(6)
            .map(|c| ABC[usize::from(c.iter().fold(0, |a, b| a * 2 + b)) << (6 - c.len())] as char)
            .collect();
        let client =
            format!(r#"{{"type":"webauthn.get","challenge":"{named}","origin":"{origin}"}}"#);
        let mut data = Hash::of(site.as_bytes()).as_bytes().to_vec();
        data.push(flags);
        data.extend(self.2.to_be_bytes());
        let signed = [data.as_slice(), Hash::of(client.as_bytes()).as_bytes()].concat();
        let given = self.0.sign(&SystemRandom::new(), &signed).unwrap();
        [client.into_bytes(), data, given.as_ref().to_vec()]
    }
}

async fn sign_in(world: &World, key: &Token) -> Result<wallet_watch::SignedIn, Fault> {
    let challenge = world.watch.begin_sign_in().await?;
    let [client_data, authenticator, given] = key.answer(SITE.origin, SITE.id, &challenge, 5);
    let answer = Assertion {
        credential: key.1.as_bytes(),
        client_data: &client_data,
        authenticator: &authenticator,
        signature: &given,
    };
    world.watch.finish_sign_in(SITE, &challenge, &answer).await
}

fn entries(keys: &Keys) -> Vec<Staffed> {
    let names = ["safety", "guard", "finance", "support", "lost"];
    let mut all: Vec<Staffed> = names
        .iter()
        .zip(&keys.0)
        .map(|(name, public)| Staffed::Key {
            credential: name.as_bytes().to_vec(),
            staff: format!("stf_{name}"),
            public: public.clone(),
            valid: (0, i64::MAX),
        })
        .collect();
    for (who, right) in [
        ("safety", "group:safety"),
        ("guard", "group:guard"),
        ("guard", "op:guard.PutExit"),
        ("finance", "op:settlement.Release"),
        ("lost", "group:safety"),
    ] {
        all.push(Staffed::Right {
            id: format!("{who}:{right}"),
            staff: format!("stf_{who}"),
            name: right.to_owned(),
        });
    }
    all
}

async fn change(world: &World, n: u32, op: &str) -> String {
    let mut object = Object::new();
    object.put("new_limit", Value::Text("2".into())).unwrap();
    let complete = object.write();
    let content = StaffContent {
        kind: StaffKind::Batch,
        op: w(op),
        reference: w("bat_1"),
        digest: Hash::of(complete.as_bytes()),
        effect: Effect::Neutral,
        amount: None,
        currency: None,
        to: None,
        not_before: Instant::from_millis(1).unwrap(),
        expires: Instant::from_millis(4_000_000_000_000).unwrap(),
    }
    .write()
    .unwrap();
    let row = format!(
        "INSERT INTO staff.change VALUES ('{}', 'S3', '{content}', '{complete}', 'stf_maker', {{c}})",
        uuid(n)
    );
    world.cell_tx("engine", &[row]).await;
    world.run_tap().await.unwrap();
    content
}

// Verifies: SAF-064, SAF-065, SAF-066.
// Example: SAF-065/a, SAF-066/a.
#[tokio::test]
#[expect(
    clippy::many_single_char_names,
    reason = "the parts of an answer and the sessions"
)]
async fn the_console_lets_in_by_key_and_shows_only_what_a_right_approves() {
    let world = World::new(Settings::default()).await;
    let watch = &world.watch;
    let tokens: Vec<Token> = ["safety", "guard", "finance", "support", "lost"]
        .map(Token::new)
        .into();
    let keys = Keys(tokens.iter().map(Token::public).collect());
    watch
        .copy_staff(&List(OLD, entries, keys.clone()))
        .await
        .unwrap();
    let [safety, guard, finance, support, lost] = tokens.try_into().ok().unwrap();

    // The support agent holds no right; a key of another person signs for nobody else.
    assert_eq!(
        sign_in(&world, &support).await.err(),
        Some(Fault::Signature)
    );
    let thief = Token(Token::new("x").0, "safety", 0);
    assert_eq!(sign_in(&world, &thief).await.err(), Some(Fault::Signature));

    // Another origin, another site, another challenge, no check of the person, used twice.
    let challenge = watch.begin_sign_in().await.unwrap();
    let other = watch.begin_sign_in().await.unwrap();
    let wrong = [
        ("https://portal.test", SITE.id, challenge, 5),
        (SITE.origin, "portal.test", challenge, 5),
        (SITE.origin, SITE.id, other, 5),
        (SITE.origin, SITE.id, challenge, 1),
    ];
    for (origin, site, signed, flags) in wrong {
        let asked = watch.begin_sign_in().await.unwrap();
        let signed = if signed == challenge { asked } else { signed };
        let [c, a, s] = safety.answer(origin, site, &signed, flags);
        let answer = Assertion {
            credential: b"safety",
            client_data: &c,
            authenticator: &a,
            signature: &s,
        };
        assert!(
            watch.finish_sign_in(SITE, &asked, &answer).await.is_err(),
            "{origin} {site} {flags}"
        );
    }
    let [c, a, s] = safety.answer(SITE.origin, SITE.id, &challenge, 5);
    let answer = Assertion {
        credential: b"safety",
        client_data: &c,
        authenticator: &a,
        signature: &s,
    };
    assert!(
        watch
            .finish_sign_in(SITE, &challenge, &answer)
            .await
            .is_ok()
    );
    assert!(
        watch
            .finish_sign_in(SITE, &challenge, &answer)
            .await
            .is_err(),
        "twice"
    );

    let s = sign_in(&world, &safety).await.unwrap();
    assert!(s.list_age.is_some_and(|age| age > 86_400_000));
    let g = sign_in(&world, &guard).await.unwrap().token;
    let f = sign_in(&world, &finance).await.unwrap().token;
    let s = s.token;
    for (token, open) in [
        (&s, [true, true, true, true]),
        (&g, [false, true, true, true]),
        (&f, [false, false, false, true]),
    ] {
        for (page, expected) in [Page::Watch, Page::Policy, Page::Exits, Page::SecondLook]
            .into_iter()
            .zip(open)
        {
            assert_eq!(
                watch.open_page(token, page).await.is_ok(),
                expected,
                "{page:?}"
            );
        }
    }

    let batch = change(&world, 1, "settlement.Release").await;
    change(&world, 2, "guard.PutExit").await;
    let (batch_id, exit_id) = (uuid(1), uuid(2));
    assert_eq!(
        watch.console_changes(&f).await.unwrap(),
        std::slice::from_ref(&batch_id)
    );
    assert_eq!(
        watch.console_changes(&g).await.unwrap(),
        std::slice::from_ref(&exit_id)
    );
    assert_eq!(watch.console_changes(&s).await.unwrap().len(), 2);
    assert_eq!(
        watch.console_change(&f, &exit_id).await.err(),
        Some(Fault::Missing)
    );
    let sign = |who: &str| signature(who, batch.as_bytes());
    // A change that the person may not sign, and an approval by `safety` alone.
    let refused = watch
        .console_give(&g, &batch_id, false, &sign("stf_guard"), &Signed)
        .await;
    assert_eq!(refused, Err(Fault::Missing));
    let refused = watch
        .console_give(&s, &batch_id, false, &sign("stf_safety"), &Signed)
        .await;
    assert_eq!(refused, Err(Fault::Signature));
    let given = watch
        .console_give(&f, &batch_id, false, &sign("stf_finance"), &Signed)
        .await;
    assert_eq!(given, Ok(1));
    watch.end_session(&f).await.unwrap();
    assert!(watch.console_changes(&f).await.is_err());

    // Stopped and ended keys, ended rights and persons: no copy brings them back, and an open
    // session ends with them.
    let lost_session = sign_in(&world, &lost).await.unwrap().token;
    watch
        .copy_staff(&List(
            OLD,
            |_| vec![Staffed::KeyEnd(b"lost".to_vec())],
            keys.clone(),
        ))
        .await
        .unwrap();
    assert!(watch.open_page(&lost_session, Page::Watch).await.is_err());
    watch
        .copy_staff(&List(OLD, entries, keys.clone()))
        .await
        .unwrap();
    assert!(sign_in(&world, &lost).await.is_err());
    let back = world
        .owner
        .execute(
            "UPDATE watch.console_key SET ended = false WHERE ended",
            &[],
        )
        .await;
    assert!(back.is_err());
    // A stop of the key, as the watch orders it: the credential `guard` in base64url.
    watch
        .stop("key:Z3VhcmQ", "lost", By::Staff("stf_safety"))
        .await
        .unwrap()
        .unwrap();
    assert!(watch.open_page(&g, Page::Policy).await.is_err());
    assert!(sign_in(&world, &guard).await.is_err());
    let ends: fn(&Keys) -> Vec<Staffed> = |_| {
        vec![
            Staffed::PersonEnd("stf_finance".into()),
            Staffed::RightEnd("safety:group:safety".into()),
        ]
    };
    watch
        .copy_staff(&List(OLD, ends, keys.clone()))
        .await
        .unwrap();
    watch.copy_staff(&List(OLD, entries, keys)).await.unwrap();
    assert!(watch.open_page(&s, Page::Watch).await.is_err());
    assert!(sign_in(&world, &finance).await.is_err());
    assert!(sign_in(&world, &safety).await.is_err());
}

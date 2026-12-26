// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The bank's own sign-in in a browser, attacked: other issuer, audience, algorithm, nonce,
//! times, state, value of PKCE and browser, a code used twice and a bank that is silent.

use std::sync::Arc;

use crate::bank::FakeBank;
use aws_lc_rs::digest::{SHA256, digest};
use identity::{AddProofRequest, Bank, BankKey, BankPublic, Settings};
use identity::{IdentityError as E, IdentityExternalAnswer, IdentityExternalStart, IdentityProof};
use identity::{IdentitySignInStart, IdentityWay, op};
use kit_contract::{Base64, Halt, Token};
use kit_ids::SessionId;

use crate::phone::{base64, row_id, trusted};
use crate::web::{finish, with};
use crate::world::{PARTY, PhoneKey, World, public};

pub(crate) const VERIFIER: &str = "a-value-that-only-the-caller-keeps-0123456789";

pub(crate) fn config(bank: &Arc<FakeBank>) -> Bank {
    Bank {
        issuer: "https://bank.example".to_owned(),
        client_id: "wallet".to_owned(),
        scope: "openid".to_owned(),
        authorize: "https://bank.example/authorize".to_owned(),
        redirect: "https://portal.example/back".to_owned(),
        keys: vec![BankKey {
            kid: "bank-1".to_owned(),
            key: BankPublic::Es256(bank.public_key()),
        }],
    }
}

fn url64(bytes: &[u8]) -> String {
    let text = base64(bytes);
    text.trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
}

pub(crate) fn challenge() -> String {
    url64(digest(&SHA256, VERIFIER.as_bytes()).as_ref())
}

pub(crate) struct Begun {
    pub(crate) session: SessionId,
    pub(crate) browser: PhoneKey,
    pub(crate) state: String,
    pub(crate) nonce: String,
}

pub(crate) async fn world(linked: bool) -> (World, Arc<FakeBank>) {
    let world = World::new().await;
    let bank = Arc::new(FakeBank::new());
    *world.answers.bank.lock().unwrap() = Some(bank.clone());
    let world = world.settle(Settings::default());
    trusted(&world);
    if linked {
        // Nothing enters a link yet; the row stands for whoever will.
        let party = row_id(PARTY);
        let subject = world.sign_in.external_subject("subject-1");
        world.write(&format!(
            "INSERT INTO identity.external_link (issuer, subject_hash, party_id) VALUES
             ('https://bank.example', decode('{}', 'hex'), '{party}')",
            crate::world::hex(&subject)
        ));
    }
    (world, bank)
}

pub(crate) async fn begin(world: &World) -> Begun {
    let browser = PhoneKey::new();
    let start = IdentitySignInStart::External(IdentityExternalStart {
        code_challenge: Token::parse(&challenge()).unwrap(),
        public_key: Some(Base64::parse(&base64(&browser.public())).unwrap()),
    });
    let answer = world.start(start).await;
    let address = answer.external_address.unwrap();
    let address = address.as_str();
    assert!(address.starts_with("https://bank.example/authorize?response_type=code&"));
    assert!(address.contains("code_challenge_method=S256"));
    let of = |name: &str| {
        let from = address.split_once(&format!("&{name}=")).unwrap().1;
        from.split('&').next().unwrap().to_owned()
    };
    Begun {
        session: answer.session_id,
        browser,
        state: of("state"),
        nonce: of("nonce"),
    }
}

/// The claims of a right token; a change replaces one of them.
pub(crate) fn claims(world: &World, nonce: &str, changed: (&str, &str)) -> String {
    let now = world.now().unix_millis() / 1000;
    let mut all = vec![
        ("iss", "\"https://bank.example\"".to_owned()),
        ("aud", "\"wallet\"".to_owned()),
        ("sub", "\"subject-1\"".to_owned()),
        ("nonce", format!("\"{nonce}\"")),
        ("iat", now.to_string()),
        ("exp", (now + 300).to_string()),
    ];
    for (name, value) in &mut all {
        if *name == changed.0 {
            changed.1.clone_into(value);
        }
    }
    let members: Vec<String> = all.iter().map(|(n, v)| format!("\"{n}\":{v}")).collect();
    format!("{{{}}}", members.join(","))
}

pub(crate) const HEADER: &str = r#"{"alg":"ES256","kid":"bank-1"}"#;

pub(crate) async fn hand_in(
    world: &World,
    session: SessionId,
    (code, state, verifier): (&str, &str, &str),
) -> Result<(), Halt<E>> {
    let token = |text: &str| Token::parse(text).unwrap();
    let request = AddProofRequest {
        session_id: session,
        proof: IdentityProof::External(IdentityExternalAnswer {
            code: token(code),
            state: token(state),
            code_verifier: token(verifier),
        }),
    };
    let admitted = public::<op::AddProof>();
    let mut context = world.context();
    let done = world.sign_in.add_proof(&mut context, &admitted, request);
    done.await.map(drop)
}

/// `CompleteSignIn` with a pass that this browser key has signed.
pub(crate) async fn done(
    world: &World,
    session: SessionId,
    browser: &PhoneKey,
) -> Result<identity::CompleteSignInResponse, String> {
    *world.answers.browser_key.lock().unwrap() = Some(browser.thumbprint());
    finish(world, with(session, None)).await
}

fn failed(answer: &Result<(), Halt<E>>) {
    assert!(
        matches!(answer, Err(Halt::Module(E::ExternalSignInFailed))),
        "{answer:?}"
    );
}

// Verifies: IDN-035.
#[tokio::test(flavor = "multi_thread")]
async fn the_linked_person_gets_a_session_bound_to_the_browser_key() {
    let (world, bank) = world(true).await;
    let begun = begin(&world).await;
    let token = bank.sign(HEADER, &claims(&world, &begun.nonce, ("", "")));
    bank.signed_in("code-1", &challenge(), token);
    hand_in(&world, begun.session, ("code-1", &begun.state, VERIFIER))
        .await
        .unwrap();
    // Another browser cannot finish it.
    let other = done(&world, begun.session, &PhoneKey::new()).await;
    assert!(other.is_err(), "{other:?}");
    let signed = done(&world, begun.session, &begun.browser).await.unwrap();
    assert_eq!(signed.session.way, Some(IdentityWay::Code));
}

// Verifies: IDN-035, IDN-036.
#[tokio::test(flavor = "multi_thread")]
async fn a_token_that_does_not_hold_and_a_wrong_answer_give_nothing() {
    let (world, bank) = world(true).await;
    let stranger = FakeBank::new();
    let late = (world.now().unix_millis() / 1000 - 1).to_string();
    let old = (world.now().unix_millis() / 1000 - 3600).to_string();
    let wrong: [(&str, &str); 7] = [
        ("iss", "\"https://other.example\""),
        ("aud", "\"another\""),
        ("aud", "[\"wallet\",\"another\"]"),
        ("nonce", "\"an-old-nonce\""),
        ("exp", &late),
        ("iat", &old),
        ("sub", "\"\""),
    ];
    for (at, change) in wrong.into_iter().enumerate() {
        let begun = begin(&world).await;
        let code = format!("claims-{at}");
        let token = bank.sign(HEADER, &claims(&world, &begun.nonce, change));
        bank.signed_in(&code, &challenge(), token);
        failed(&hand_in(&world, begun.session, (&code, &begun.state, VERIFIER)).await);
        assert!(done(&world, begun.session, &begun.browser).await.is_err());
    }
    for (at, header) in [
        r#"{"alg":"none","kid":"bank-1"}"#,
        r#"{"alg":"HS256","kid":"bank-1"}"#,
        r#"{"alg":"ES256","kid":"unknown"}"#,
        r#"{"alg":"ES256","kid":"bank-1","crit":["x"]}"#,
        "another signer",
    ]
    .into_iter()
    .enumerate()
    {
        let begun = begin(&world).await;
        let code = format!("header-{at}");
        let body = claims(&world, &begun.nonce, ("", ""));
        let token = if at == 4 {
            stranger.sign(HEADER, &body)
        } else {
            bank.sign(header, &body)
        };
        bank.signed_in(&code, &challenge(), token);
        failed(&hand_in(&world, begun.session, (&code, &begun.state, VERIFIER)).await);
    }
    // Another state or value of PKCE; then the right ones still work, and only once.
    let begun = begin(&world).await;
    let token = bank.sign(HEADER, &claims(&world, &begun.nonce, ("", "")));
    bank.signed_in("good", &challenge(), token.clone());
    let session = begun.session;
    failed(&hand_in(&world, session, ("good", "another-state", VERIFIER)).await);
    failed(&hand_in(&world, session, ("good", &begun.state, "another-verifier")).await);
    hand_in(&world, session, ("good", &begun.state, VERIFIER))
        .await
        .unwrap();
    bank.signed_in("second", &challenge(), token.clone());
    failed(&hand_in(&world, session, ("second", &begun.state, VERIFIER)).await);
    // The code counts once, also for another sign-in and if the bank would take it again.
    let next = begin(&world).await;
    bank.signed_in("good", &challenge(), token);
    failed(&hand_in(&world, next.session, ("good", &next.state, VERIFIER)).await);
}

// Verifies: IDN-036.
#[tokio::test(flavor = "multi_thread")]
async fn a_person_without_a_link_and_a_silent_bank_get_their_own_answers() {
    let (world, bank) = world(false).await;
    let begun = begin(&world).await;
    let token = bank.sign(HEADER, &claims(&world, &begun.nonce, ("", "")));
    bank.signed_in("code-1", &challenge(), token);
    let answer = hand_in(&world, begun.session, ("code-1", &begun.state, VERIFIER)).await;
    assert!(
        matches!(answer, Err(Halt::Module(E::ExternalNotLinked))),
        "{answer:?}"
    );
    assert!(done(&world, begun.session, &begun.browser).await.is_err());
    // The database lets such a sign-in become no session.
    let session = row_id(&begun.session.to_string());
    let forced = world.attempt(&format!(
        "UPDATE identity.session SET state = 'active', party_id = '{}', way = 'code', key = 'k',
         signed_in_at = now(), sign_in_evidence = 'e' WHERE id = '{session}'",
        row_id(PARTY)
    ));
    assert!(forced.unwrap_err().contains("no proof for this browser"));
    *world.answers.bank_silent.lock().unwrap() = true;
    let begun = begin(&world).await;
    failed(&hand_in(&world, begun.session, ("code-2", &begun.state, VERIFIER)).await);
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a trusted person sees and may refuse, what first payments do, the hints of the phone,
//! the texts of warnings and the start page.

#![allow(clippy::panic)]

use core::time::Duration;

use kit_contract::{Halted, Language, PersonalNote, PersonalText, Principal, Refusal, Token};
use kit_ids::{Instant, MovementId};
use kit_money::{Currency, Money};
use trust::{
    ForbiddenWords, Payment, TrustError, TrustFirstPayment, TrustHint, TrustedRule, WarningWording,
    WordingFault, check_warning_texts, counted_hint, op, warning_language,
};

use crate::people::{first, of, scope};
use crate::world::{OTHER, OWNER, PERSON, Who, World, halted, key, party, person};

fn payment(number: u32, minor: i64, payee: &str) -> Payment {
    Payment {
        payer: party(PERSON),
        submitted_by: party(PERSON),
        movement: MovementId::parse(&format!("mov_01m8qedc00e00800000000{number:04}")).unwrap(),
        amount: Money::new(Currency::parse("ETB").unwrap(), minor),
        payee: payee.to_owned(),
        also: Vec::new(),
    }
}

fn code(refusal: Refusal<TrustError>) -> String {
    halted(Halted::from(refusal.pass()))
}

fn principal(who: Who) -> Principal {
    person::<op::Resign>(who, key())
        .unwrap()
        .principal()
        .clone()
}

impl World {
    async fn decided(&self, payment: &Payment) -> TrustedRule {
        let mut ctx = self.context();
        let found = self.module.trusted_rule(&mut ctx, payment).await;
        found.map_err(code).unwrap()
    }

    async fn says_no(&self, who: Who, payment: &Payment, note: &str) -> Result<(), String> {
        let mut ctx = self.context();
        let note = PersonalNote::parse(note.to_owned()).unwrap();
        let done = self
            .module
            .decline_payment(&mut ctx, &principal(who), payment, Some(&note))
            .await;
        done.map_err(code)
    }

    async fn shown(&self, who: Who, payment: &Payment) -> Result<Money, String> {
        let mut ctx = self.context();
        let name = PersonalText::new("Payer".to_owned());
        let seen = self
            .module
            .trusted_view(&mut ctx, &principal(who), payment, name, Vec::new())
            .await;
        seen.map(|v| v.amount).map_err(code)
    }
}

// Verifies: TRS-033, TRS-034. Example: TRS-034/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_decline_is_told_and_the_next_payment_to_the_payee_asks_again() {
    let world = World::new().await;
    let made = world
        .invite(OWNER.plus(1), scope(OTHER, 1_000))
        .await
        .unwrap();
    world
        .answer(of(OTHER).approving(2), &made, true)
        .await
        .unwrap();
    let shop = payment(1, 5_000, "account-1");
    world.decided(&shop).await;
    let not_found = Err("WLT-0004".to_owned());
    assert_eq!(world.shown(OWNER, &shop).await, not_found.clone());
    let seen = world.shown(of(OTHER), &shop).await;
    assert_eq!(seen, Ok(shop.amount));
    let by_payer = world.says_no(OWNER, &shop, "no").await;
    assert_eq!(by_payer, Err("WLT-0004".to_owned()));

    world
        .says_no(of(OTHER), &shop, "I know them")
        .await
        .unwrap();
    world.says_no(of(OTHER), &shop, "again").await.unwrap();
    let TrustedRule::Declined { by, note } = world.decided(&shop).await else {
        panic!("declined")
    };
    assert_eq!(by, party(OTHER));
    assert!(note.is_some());
    let kept = world
        .ask("SELECT position('I know' IN encode(decline_note, 'escape')) FROM trust.payment_wait");
    assert_eq!(kept, "0", "the note is sealed");
    assert!(world.shown(of(OTHER), &shop).await.is_err());
    let mut ctx = world.context();
    let confirmer = principal(of(OTHER).approving(3));
    let late = world.module.confirm_payment(&mut ctx, &confirmer, &shop);
    assert!(late.await.is_err());
    // Below the threshold, and yet to the same payee within a day.
    let small = payment(2, 1, "account-1");
    let waits = world.decided(&small).await;
    assert!(matches!(waits, TrustedRule::Waits { .. }), "{waits:?}");
    let elsewhere = payment(3, 1, "account-2");
    assert_eq!(world.decided(&elsewhere).await, TrustedRule::Free);
}

// Verifies: TRS-037, TRS-030.
#[tokio::test(flavor = "multi_thread")]
async fn a_first_payment_names_its_time_or_is_refused() {
    use trust::FirstPaymentRule;
    let world = World::new().await;
    let rule = async || {
        let mut ctx = world.context();
        let found = world
            .module
            .first_payment_rule(&mut ctx, party(PERSON))
            .await;
        found.map_err(code)
    };
    assert_eq!(rule().await, Ok(FirstPaymentRule::AtOnce));
    world.stub.state().floor = Some(Duration::from_secs(3600));
    let leaves = rule().await.unwrap();
    assert!(
        matches!(leaves, FirstPaymentRule::LeavesAt(_)),
        "{leaves:?}"
    );
    world.stub.state().floor = None;
    assert!(rule().await.is_err(), "an unknown floor is not at once");
    world.stub.state().floor = Some(Duration::ZERO);
    let off = first(TrustFirstPayment::Off, None);
    world.choose(OWNER.approving(1), off).await.unwrap();
    assert_eq!(rule().await, Err("WLT-2412".to_owned()));
}

// Verifies: TRS-075.
#[test]
fn an_old_missing_or_later_hint_is_unknown() {
    let at = |ms| Instant::from_unix_millis(ms).unwrap();
    let max = Duration::from_secs(60);
    let yes = Some(TrustHint::Yes);
    let counted = |value, taken| counted_hint(value, taken, at(100_000), max);
    assert_eq!(counted(yes, Some(at(40_000))), TrustHint::Yes);
    for (value, taken) in [
        (yes, Some(at(39_999))),
        (yes, Some(at(100_001))),
        (yes, None),
        (None, Some(at(100_000))),
    ] {
        assert_eq!(counted(value, taken), TrustHint::Unknown);
    }
}

fn words(language: &Language) -> Option<ForbiddenWords> {
    let list = |w: &str| w.split(',').map(str::to_owned).collect();
    (language.as_str() == "en").then(|| ForbiddenWords {
        names: list("example bank"),
        blame: list("your fault,careless"),
        rules: list("rule,block list"),
        promises: list("safe,checked,guaranteed"),
    })
}

// Verifies: TRS-044, TRS-046. Example: TRS-044/a.
#[test]
fn a_text_that_promises_blames_or_names_is_not_released() {
    let en = Language::parse("en").unwrap();
    let am = Language::parse("am").unwrap();
    let wording = |language: &Language, text: &str| WarningWording {
        language: language.clone(),
        text: text.to_owned(),
        audio: Some(Token::parse("audio-1").unwrap()),
    };
    let active = [en.clone()];
    let check = |text| check_warning_texts(&active, &[wording(&en, text)], words);
    assert_eq!(check("Somebody may be deceiving you. Stop and ask."), []);
    for (text, fault) in [
        (
            "This payment was checked and is safe",
            WordingFault::Promise(en.clone()),
        ),
        ("It is YOUR  fault!", WordingFault::Blame(en.clone())),
        ("A rule matched", WordingFault::Rules(en.clone())),
        ("Call Example-Bank", WordingFault::Name(en.clone())),
    ] {
        assert!(check(text).contains(&fault), "{text}");
    }
    let both = [en.clone(), am.clone()];
    let found = check_warning_texts(&both, &[wording(&en, "Stop.")], words);
    assert_eq!(found, [WordingFault::Missing(am.clone())]);
    let unread = WarningWording {
        audio: None,
        ..wording(&am, "x")
    };
    let found = check_warning_texts(&both, &[wording(&en, "Stop."), unread], words);
    assert!(found.contains(&WordingFault::NoAudio(am.clone())));
    assert!(found.contains(&WordingFault::NoWords(am.clone())));
    let written = [en.clone()];
    assert_eq!(warning_language(&am, &both, &written), Some(&en));
    assert_eq!(
        warning_language(&am, std::slice::from_ref(&am), &written),
        None
    );
}

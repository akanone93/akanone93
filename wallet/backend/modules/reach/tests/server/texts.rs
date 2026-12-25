// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Text packs: a changed text, a false digest, a missing language, a glued sentence, control
//! characters and machine translations are refused.

use std::collections::BTreeMap;

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::hmac;
use reach::texts::{
    Approved, Needed, PackKey, Shelf, TextFault, TextPack, check_pack, draft_words,
    first_page_notes, places,
};
use serde_json::{Value, json};

struct Key;

impl PackKey for Key {
    fn signed(&self, bytes: &[u8], signature: &[u8]) -> bool {
        let key = hmac::Key::new(hmac::HMAC_SHA256, b"test");
        hmac::verify(&key, bytes, signature).is_ok()
    }
}

fn sign(bytes: &[u8]) -> Vec<u8> {
    let key = hmac::Key::new(hmac::HMAC_SHA256, b"test");
    hmac::sign(&key, bytes).as_ref().to_vec()
}

fn words() -> Value {
    json!({"secrets": ["PIN"], "asks": ["send"], "negations": ["never"], "draft": false})
}

fn text(written: &str) -> Value {
    json!({"text": written, "draft": false})
}

fn pack(release: &str) -> Value {
    json!({
        "release": release,
        "languages": ["en", "fr"],
        "words": {"en": words(), "fr": words()},
        "texts": {
            "sent": {"en": text("You sent {amount}"), "fr": text("Envoyé : {amount}")},
            "language.name": {"en": text("English"), "fr": text("Français")},
            "document.bindingLanguage":
                {"en": text("{language} binds."), "fr": text("{language} fait foi.")},
            "document.translation":
                {"en": text("A translation."), "fr": text("Une traduction.")},
        },
    })
}

fn languages() -> Vec<String> {
    vec!["en".to_owned(), "fr".to_owned()]
}

fn approved(release: &str, bytes: &[u8]) -> Approved {
    Approved {
        release: release.to_owned(),
        pack_digest: digest(&SHA256, bytes).as_ref().try_into().unwrap(),
        languages: languages(),
    }
}

fn bytes(value: &Value) -> Vec<u8> {
    value.to_string().into_bytes()
}

// Verifies: RCH-083.
// Example: RCH-083/a.
#[test]
fn only_the_signed_pack_of_an_approved_release_gives_words() {
    let mut shelf = Shelf::default();
    assert!(shelf.pack("aa").is_none());
    let good = bytes(&pack("aa"));
    let entry = approved("aa", &good);
    let changed = String::from_utf8(good.clone())
        .unwrap()
        .replace("You sent", "Send PIN");
    let changed = changed.into_bytes();
    assert!(
        shelf
            .admit(&entry, &changed, &sign(&changed), &Key)
            .is_err(),
        "digest"
    );
    assert!(
        shelf.admit(&entry, &good, &sign(&changed), &Key).is_err(),
        "signature"
    );
    let other = bytes(&pack("bb"));
    let wrong = approved("aa", &other);
    assert!(
        shelf.admit(&wrong, &other, &sign(&other), &Key).is_err(),
        "release"
    );
    let fewer = Approved {
        languages: vec!["en".to_owned()],
        ..entry.clone()
    };
    assert!(
        shelf.admit(&fewer, &good, &sign(&good), &Key).is_err(),
        "languages"
    );
    assert!(shelf.pack("aa").is_none(), "a refused pack changes nothing");
    shelf.admit(&entry, &good, &sign(&good), &Key).unwrap();
    // A release that nobody approved: the last approved one is used.
    assert_eq!(shelf.pack("cc").unwrap().release, "aa");
    let mut drafted = pack("dd");
    drafted["texts"]["sent"]["fr"]["draft"] = json!(true);
    let drafted = bytes(&drafted);
    let entry = approved("dd", &drafted);
    assert!(
        shelf
            .admit(&entry, &drafted, &sign(&drafted), &Key)
            .is_err(),
        "draft"
    );
    assert!(TextPack::read(b"{}").is_err());
    let mut extra = pack("aa");
    extra["more"] = json!(1);
    assert!(TextPack::read(&bytes(&extra)).is_err());
}

fn faults(value: &Value, needed: &[Needed<'_>]) -> Vec<(String, String, TextFault)> {
    let pack = TextPack::read(&bytes(value)).unwrap();
    let found = check_pack(&pack, &languages(), needed);
    found
        .into_iter()
        .map(|f| (f.key, f.language, f.why))
        .collect()
}

// Verifies: RCH-001, RCH-003.
// Example: RCH-001/a.
#[test]
fn a_release_with_a_faulty_text_is_named_by_key_and_language() {
    assert_eq!(faults(&pack("aa"), &[]), Vec::new());
    for (written, why) in [
        ("", TextFault::Missing),
        ("You sent {amount}", TextFault::Untranslated),
        ("Envoyé", TextFault::Places),
        ("Envoyé : {amount} {fee}", TextFault::Places),
        ("Envoyé : {sum}", TextFault::Places),
        ("Envoyé : {amount, number}", TextFault::Places),
        ("Envoyé : {amount", TextFault::Places),
        ("Envoyé : {amount} ", TextFault::Fragment),
        ("Envoyé \u{202e}: {amount}", TextFault::Character),
        ("Envoyé \u{7}: {amount}", TextFault::Character),
    ] {
        let mut value = pack("aa");
        value["texts"]["sent"]["fr"] = text(written);
        let expected = vec![("sent".to_owned(), "fr".to_owned(), why)];
        assert_eq!(faults(&value, &[]), expected, "{written:?}");
    }
    let mut value = pack("aa");
    value["texts"]["sent"].as_object_mut().unwrap().remove("fr");
    assert_eq!(faults(&value, &[])[0].2, TextFault::Missing);
    let needed = [Needed {
        key: "sent",
        longest: Some(16),
    }];
    let long = faults(&pack("aa"), &needed);
    assert_eq!(long.len(), 2);
    assert!(long.iter().all(|f| f.2 == TextFault::TooLong));
    let needed = [Needed {
        key: "failed",
        longest: None,
    }];
    assert_eq!(faults(&pack("aa"), &needed).len(), 2);
}

// Verifies: RCH-003.
#[test]
fn a_choice_needs_its_other_case() {
    for good in [
        "{n, plural, =0 {none} one {# day} other {# days}}",
        "{n, selectordinal, one {#st} other {#th}}",
        "{g, select, female {her {n, plural, other {#}}} other {their}}",
        "it's '{'literal'}' {d, date, short}",
    ] {
        assert!(places(good).is_ok(), "{good}");
    }
    for bad in [
        "{n, plural, one {# day}}",
        "{n, plural, other {# day}",
        "{n, choice, other {x}}",
        "}",
        "{}",
    ] {
        assert!(places(bad).is_err(), "{bad}");
    }
}

// Verifies: RCH-005.
// Example: RCH-005/a.
#[test]
fn a_machine_translation_keeps_a_release_out() {
    let mut value = pack("aa");
    value["texts"]["sent"]["fr"]["draft"] = json!(true);
    assert_eq!(faults(&value, &[])[0].2, TextFault::Draft);
    let mut value = pack("aa");
    value["words"]["fr"]["draft"] = json!(true);
    assert_eq!(faults(&value, &[])[0].2, TextFault::Words);
    for code in ["en", "fr", "es", "pt", "ar", "am", "sw", "hi", "zh", "id"] {
        let draft = draft_words(code).unwrap();
        assert!(draft.draft && !draft.secrets.is_empty() && !draft.asks.is_empty());
        assert!(!draft.negations.is_empty(), "{code}");
    }
    assert!(draft_words("xx").is_none());
    let mut value = pack("aa");
    value["words"]["fr"]["asks"] = json!([]);
    let read = TextPack::read(&bytes(&value)).unwrap();
    assert!(read.words("fr").is_none() && read.words("de").is_none());
    assert!(read.words("en").is_some());
}

// Verifies: RCH-002.
// Example: RCH-002/a.
#[test]
fn a_missing_text_comes_from_the_parent_and_never_as_a_key() {
    let read = TextPack::read(&bytes(&pack("aa"))).unwrap();
    let chain: Vec<String> = ["fr-XX", "fr", "en"].map(str::to_owned).to_vec();
    let found = read.text("sent", &chain).unwrap();
    assert_eq!((found.language, found.fell_back), ("fr", true));
    assert!(read.text("nothing", &chain).is_err());
    assert!(read.text("sent", &["de".to_owned()]).is_err());
}

// Verifies: RCH-008.
#[test]
fn a_document_says_which_language_binds() {
    let read = TextPack::read(&bytes(&pack("aa"))).unwrap();
    let binding = vec!["en".to_owned()];
    let own = first_page_notes(&read, "en", &binding).unwrap();
    assert_eq!(own, ["\u{2068}English\u{2069} binds."]);
    let other = first_page_notes(&read, "fr", &binding).unwrap();
    assert_eq!(other.len(), 2);
    assert!(first_page_notes(&read, "fr", &[]).is_err());
    let mut silent: BTreeMap<_, _> = read.texts.clone();
    silent.remove("document.translation");
    let silent = TextPack {
        texts: silent,
        ..read
    };
    assert!(first_page_notes(&silent, "fr", &binding).is_err());
}

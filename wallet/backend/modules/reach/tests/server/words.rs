// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Words and contents of the tests.

use proofs::{
    Act, Binding, Channel, Content, Money, MovementType, Payee, PayeeName, Payment, Step, content,
};
use reach::ussd::{ActWords, PageWords, secret_page};

use crate::gateway::{SecretStep, w};

fn map(pairs: &[(&str, &str)]) -> std::collections::BTreeMap<String, String> {
    let own = |(k, v): &(&str, &str)| ((*k).to_owned(), (*v).to_owned());
    pairs.iter().map(own).collect()
}

pub(crate) fn english() -> PageWords {
    let act = |title: &str, ask: &str| ActWords {
        title: title.to_owned(),
        ask: ask.to_owned(),
    };
    PageWords {
        acts: [
            ("payment_send", act("Send", "Enter PIN")),
            ("view", act("", "Enter PIN to see this page")),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect(),
        labels: map(&[
            ("amount", "{v}"),
            ("to_account", "to {v}"),
            ("to_name", "{v}."),
            ("name_check", "{v}."),
            ("charges", "Fee {v}."),
            ("total", "Total {v}."),
        ]),
        codes: map(&[
            ("name_check.differs", "Name differs"),
            ("name_check.not_checked", "Name not checked"),
        ]),
        more: "1 Next".to_owned(),
        pin_words: vec!["pin".to_owned()],
    }
}

/// The same in a script that GSM-7 has not.
pub(crate) fn amharic() -> PageWords {
    let mut words = english();
    words
        .labels
        .insert("to_account".to_owned(), "ወደ {v}".to_owned());
    words
        .labels
        .insert("charges".to_owned(), "የአገልግሎት ክፍያ መጠን {v}".to_owned());
    words
        .labels
        .insert("total".to_owned(), "ድምር {v}".to_owned());
    let send = words.acts.get_mut("payment_send").unwrap();
    "ላክ".clone_into(&mut send.title);
    "ፒን ያስገቡ".clone_into(&mut send.ask);
    words.pin_words = vec!["pin".to_owned(), "ፒን".to_owned()];
    words
}

pub(crate) fn money(minor: u64) -> Money {
    Money::new(minor, w("ETB")).unwrap()
}

/// ETB 500.00 to a number, with a fee of ETB 5.00.
pub(crate) fn payment(to: &str) -> Payment {
    Payment {
        movement: MovementType::P2pTransfer,
        step: Step::Order,
        amount: money(50_000),
        payee: Payee::new(w(&format!("phone:{to}")), None).unwrap(),
        name: PayeeName::Confirmed(w("Alemu Bekele")),
        charges: money(500),
        exchange: None,
        date: None,
        from: None,
    }
}

pub(crate) fn ussd_content(facts: &impl Act) -> Content {
    let binding = Binding {
        reference: w("qte_01jv0000000000000000000000"),
        until: w("2026-12-22T09:20:04.120Z"),
    };
    content(facts, &binding, Channel::Ussd).unwrap()
}

/// The step that an honest platform sends for these facts.
pub(crate) fn step(facts: &impl Act, words: &PageWords) -> SecretStep {
    let content = ussd_content(facts);
    SecretStep {
        wanted: secret_page(&content, words).unwrap().shown(),
        content: content.write().unwrap().into_bytes(),
        release: "release-1",
    }
}

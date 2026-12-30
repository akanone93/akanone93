// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The stand-in of the pack, the features, messages and `payment_network`, and a collection
//! of three payers with their mandates.

use core::fmt::Write as _;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use business::{
    AskedMandate, Charge, Collected, Container, DebitOutcome, DebitTerms, Debits, PayerSays,
    Unavailable,
};
use kit_contract::Body;
use kit_contract::testing::{COMPANY, OTHER_PERSON, PERSON};
use kit_db::Work;
use kit_ids::{PartyId, WalletId};
use kit_money::Money;
use serde_json::{Value, json};

use crate::files::{company, proven, upload};
use crate::files_vault::Vault;
use crate::world::{World, id, uuid};

#[derive(Default)]
#[expect(clippy::struct_excessive_bools, reason = "switches of a stand-in")]
pub(crate) struct Net {
    /// The pack or the feature is off.
    pub(crate) off: bool,
    /// Nobody answers.
    pub(crate) down: bool,
    pub(crate) notice: u16,
    /// The hand-over gets no answer.
    pub(crate) silent: bool,
    pub(crate) refuses: bool,
    pub(crate) announced: Vec<String>,
    /// The payer accounts that the wallet knows, and what the payer says of a mandate.
    pub(crate) payers: BTreeMap<String, PartyId>,
    pub(crate) says: Option<PayerSays>,
    pub(crate) told: Vec<(PartyId, String)>,
    /// Every hand-over, also one without an answer.
    pub(crate) collected: Vec<String>,
    pub(crate) outcomes: BTreeMap<String, DebitOutcome>,
    pub(crate) held: Vec<String>,
    pub(crate) released: Vec<String>,
    /// Reference, amount and the part out of the reserve of each booking of a return.
    pub(crate) booked: Vec<(String, i64, i64)>,
    /// The most that a booking covers.
    pub(crate) covers: Option<i64>,
}

#[derive(Default)]
pub(crate) struct Network(Mutex<Net>);

impl Network {
    pub(crate) fn said(&self) -> MutexGuard<'_, Net> {
        self.0.lock().unwrap()
    }

    fn answer<'a, T: Send + 'a>(
        &self,
        with: impl FnOnce(&mut Net) -> Option<T>,
    ) -> Work<'a, T, Unavailable> {
        let mut said = self.said();
        let done = if said.down { None } else { with(&mut said) };
        Box::pin(core::future::ready(done.ok_or(Unavailable)))
    }
}

impl Debits for Network {
    fn terms(&self, _: PartyId) -> Work<'_, Option<DebitTerms>, Unavailable> {
        self.answer(|said| {
            Some((!said.off).then_some(DebitTerms {
                notice_days: said.notice,
                refund_days: 30,
                mandate_days: 365,
            }))
        })
    }

    fn fee<'a>(&'a self, _: PartyId, c: &'a Container) -> Work<'a, Money, Unavailable> {
        self.answer(|_| Some(Money::new(c.total.currency(), 0)))
    }

    fn payer_of<'a>(
        &'a self,
        _: PartyId,
        account: &'a str,
    ) -> Work<'a, Option<PartyId>, Unavailable> {
        self.answer(|said| Some(said.payers.get(account).copied()))
    }

    fn ask_payer<'a>(
        &'a self,
        _: PartyId,
        _: &'a AskedMandate,
    ) -> Work<'a, PayerSays, Unavailable> {
        self.answer(|said| said.says)
    }

    fn tell_payer<'a>(
        &'a self,
        _: PartyId,
        payer: PartyId,
        mandate: &'a AskedMandate,
    ) -> Work<'a, (), Unavailable> {
        self.answer(|said| {
            said.told.push((payer, mandate.id.clone()));
            Some(())
        })
    }

    fn announce<'a>(&'a self, _: PartyId, c: &'a Charge) -> Work<'a, (), Unavailable> {
        self.answer(|said| {
            said.announced.push(c.reference.clone());
            Some(())
        })
    }

    fn collect_debit<'a>(&'a self, _: PartyId, c: &'a Charge) -> Work<'a, Collected, Unavailable> {
        self.answer(|said| {
            said.collected.push(c.reference.clone());
            let refused = Collected::Refused("AC04".to_owned());
            let answer = if said.refuses {
                refused
            } else {
                Collected::Accepted
            };
            (!said.silent).then_some(answer)
        })
    }

    fn hold<'a>(
        &'a self,
        _: PartyId,
        _: WalletId,
        reference: &'a str,
        _: Money,
    ) -> Work<'a, (), Unavailable> {
        self.answer(|said| {
            said.held.push(reference.to_owned());
            Some(())
        })
    }

    fn release<'a>(&'a self, _: PartyId, reference: &'a str) -> Work<'a, (), Unavailable> {
        self.answer(|said| {
            said.released.push(reference.to_owned());
            Some(())
        })
    }

    fn book_return<'a>(
        &'a self,
        _: PartyId,
        _: WalletId,
        reference: &'a str,
        amount: Money,
        reserve: Money,
    ) -> Work<'a, Money, Unavailable> {
        self.answer(|said| {
            let units = amount.minor_units();
            said.booked
                .push((reference.to_owned(), units, reserve.minor_units()));
            let taken = said.covers.map_or(units, |most| most.min(units));
            Some(Money::new(amount.currency(), taken))
        })
    }

    fn debit_outcome<'a>(
        &'a self,
        _: PartyId,
        reference: &'a str,
    ) -> Work<'a, DebitOutcome, Unavailable> {
        self.answer(|said| {
            let found = said.outcomes.get(reference).cloned();
            Some(found.unwrap_or(DebitOutcome::Unknown))
        })
    }
}

/// A day of the database, this many days from today.
pub(crate) fn day(world: &World, later: i32) -> String {
    world.one(&format!("SELECT business.today() + {later}"))
}

/// The hash that the stand-in of the vault gives the account of this name.
pub(crate) fn hash_of(account: &str) -> String {
    format!("{:02x}", account.as_bytes()[0]).repeat(32)
}

pub(crate) fn reference(line: u8) -> String {
    format!("REF00000000{line}")
}

/// Records a mandate as the role of the module; the answer of the database.
pub(crate) fn mandate(world: &World, name: &str, payer: &str, max: &str) -> String {
    let values = json!({ "reference": name, "payer_hash": hash_of(payer), "currency": "XAF",
        "signed_on": day(world, -10), "max_minor": max, "source": "uploaded" });
    let put = format!("SELECT business.put_mandate('{COMPANY}', '{values}', 365)");
    world.as_module(&put).unwrap()
}

/// Company `a` with debits joined and a collection of three payers who owe 500 each.
pub(crate) async fn charging() -> (World, Arc<Vault>, Arc<Network>) {
    let (mut world, vault) = company().await;
    let network = Arc::new(Network::default());
    world.module = world.module.with_debits(network.clone());
    let (collection, account) = (uuid(1), id("biz", "a"));
    let (wallet, title) = (id("wal", "a"), id("nte", "a"));
    let mut rows = format!(
        "INSERT INTO business.collection (id, account_id, wallet_id, title_ref, currency,
             state, created_by, cause_id)
         VALUES ('{collection}', '{account}', '{wallet}', '{title}', 'XAF', 'open',
             '{PERSON}', gen_random_uuid());"
    );
    for (line, payer) in [(1_u8, "a"), (2, "b"), (3, "c")] {
        let (payer, reference) = (id("xac", payer), reference(line));
        write!(
            rows,
            "INSERT INTO business.line (collection_id, line, account_id, payer_ref, amount,
                 reference, cause_id)
             VALUES ('{collection}', {line}, '{account}', '{payer}', 500, '{reference}',
                 gen_random_uuid());
             INSERT INTO business.reference (account_id, reference, collection_id, line,
                 cause_id)
             VALUES ('{account}', '{reference}', '{collection}', {line}, gen_random_uuid());"
        )
        .unwrap();
    }
    world.seed(&rows);
    (world, vault, network)
}

/// One line of a charge: payer, amount, line of the collection and mandate.
pub(crate) fn row(world: &World, payer: &str, amount: u32, line: u8, name: &str) -> String {
    let (reference, signed) = (reference(line), day(world, -10));
    format!("{payer},{payer},{amount},XAF,{reference},{name},{signed}\n")
}

/// Mandates for the three payers, and the three lines that rest on them.
pub(crate) fn three(world: &World) -> String {
    let payers = [("a", 1_u8, "M-a"), ("b", 2, "M-b"), ("c", 3, "M-c")];
    payers
        .iter()
        .map(|(payer, line, name)| {
            assert!(mandate(world, name, payer, "1000").contains("OK"));
            row(world, payer, 100 * u32::from(*line), *line, name)
        })
        .collect()
}

pub(crate) fn charge(world: &World, lines: &str, later: i32) -> Value {
    let text = format!("account,name,amount,currency,reference,mandate,signed\n{lines}");
    let mut sent = upload(&text, None);
    sent["kind"] = json!("BUSINESS_FILE_KIND_COLLECTIONS");
    sent["executeOn"] = json!(day(world, later));
    sent
}

/// Uploads and checks a charge; the ID of the file.
pub(crate) async fn checked(
    world: &World,
    key: u32,
    lines: &str,
    later: i32,
) -> Result<String, String> {
    let sent = charge(world, lines, later);
    let done = world.does("UploadFile", key, sent).await?;
    let file = done["fileId"].as_str().unwrap().to_owned();
    let request = json!({ "fileId": file });
    world.does("CheckFile", key + 1, request).await?;
    Ok(file)
}

/// The creator sends it and both others approve, each for the content of the file.
pub(crate) async fn approved(world: &World, key: u32, file: &str) {
    let content = world.file("content_hash", file);
    let call = proven(PERSON, key, "SubmitFile", &content);
    let request = Body::new(json!({ "fileId": file }));
    let sent = world.call(&call, "SubmitFile", request).await;
    let sent = sent.map(Body::into_value).ok().unwrap();
    let order = sent["orderId"].as_str().unwrap().to_owned();
    for (person, key) in [(OTHER_PERSON, key + 1), (&*id("pty", "h"), key + 2)] {
        let call = proven(person, key, "DecideApproval", &content);
        let request = json!({ "orderId": order, "contentVersion": 1, "contentHash": content,
            "decision": "BUSINESS_DECISION_APPROVE" });
        let done = world
            .call(&call, "DecideApproval", Body::new(request))
            .await;
        assert!(done.is_ok(), "the vote of {key} was refused");
    }
}

/// The day of an approved charge comes: its dates move back by the days that lay ahead.
pub(crate) fn arrives(world: &World, file: &str, days: i32) {
    world.seed(&format!(
        "UPDATE business.file SET execute_on = execute_on - {days} WHERE id = '{file}';
         UPDATE business.orders SET execute_on = execute_on - {days}
             WHERE content_id = '{file}';
         UPDATE business.debit SET announced_on = announced_on - {days}
             WHERE file_id = '{file}';
         UPDATE business.file SET content_hash = business.debit_content(id)
             WHERE id = '{file}';
         UPDATE business.orders SET content_hash = business.debit_content(content_id)
             WHERE content_id = '{file}';"
    ));
}

pub(crate) async fn run(world: &World) {
    let mut context = world.context();
    world.module.run_debits(&mut context).await.unwrap();
}

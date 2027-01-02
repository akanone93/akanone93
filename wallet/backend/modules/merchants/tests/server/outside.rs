// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The other modules of a test: they answer yes, answer no, or do not answer.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard};

use kit_contract::{FilePart, Token};
use kit_ids::{ApplicationId, MerchantId, MovementId, PartyId, QuoteId, StaffId, WalletId};
use merchants::{
    Answer, Application, Authority, BatchAsk, Batches, CardNews, Charge, Errand, Funds, Moved,
    Notice, Outside, Paper, RefundOrder, Started, TillSale, Unanswered, Values,
};

use crate::seed;

pub(crate) struct State {
    pub(crate) values: Values,
    /// Questions without an answer.
    pub(crate) silent: BTreeSet<&'static str>,
    /// Questions that are answered with a no, or with a yes where a no is usual.
    pub(crate) turned: BTreeSet<&'static str>,
    /// Everything that acts, once for each call.
    pub(crate) calls: Vec<String>,
    pub(crate) funds: Funds,
    pub(crate) moved: BTreeMap<String, Moved>,
    pub(crate) application: Option<Application>,
    pub(crate) card: CardNews,
    pub(crate) charge: Charge,
    pub(crate) status: u16,
}

#[derive(Clone)]
pub(crate) struct Fake(Arc<Mutex<State>>);

impl Default for Fake {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(State {
            values: seed::values(),
            silent: BTreeSet::new(),
            turned: BTreeSet::new(),
            calls: Vec::new(),
            funds: Funds::default(),
            moved: BTreeMap::new(),
            application: Some(Application {
                party: seed::party(),
                for_merchant: true,
            }),
            card: CardNews::Open,
            charge: Charge::Open,
            status: 200,
        })))
    }
}

impl Fake {
    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    /// The usual answer, unless the question is silent.
    fn say<T>(&self, name: &'static str, usual: T) -> Answer<T> {
        if self.state().silent.contains(name) {
            Err(Unanswered)
        } else {
            Ok(usual)
        }
    }

    fn ask(&self, name: &'static str, usual: bool) -> Answer<bool> {
        let turned = self.state().turned.contains(name);
        self.say(name, usual != turned)
    }

    fn act<T>(&self, name: &'static str, about: &str, usual: T) -> Answer<T> {
        let answer = self.say(name, usual)?;
        self.state().calls.push(format!("{name} {about}"));
        Ok(answer)
    }
}

fn started(refused: bool, card: Option<&str>) -> Started {
    if refused {
        Started::Refused
    } else {
        Started::Runs(card.map(str::to_owned))
    }
}

impl Outside for Fake {
    async fn values(&self) -> Answer<Values> {
        let values = self.state().values.clone();
        self.say("values", values)
    }

    async fn has_right(&self, _: PartyId, _: &str, _: &str) -> Answer<bool> {
        self.ask("has_right", true)
    }

    async fn known(&self, _: PartyId) -> Answer<bool> {
        self.ask("known", true)
    }

    async fn application(&self, _: ApplicationId) -> Answer<Option<Application>> {
        let application = self.state().application;
        self.say("application", application)
    }

    async fn wants_review(&self, _: PartyId) -> Answer<bool> {
        self.ask("wants_review", false)
    }

    async fn own_record(&self, _: StaffId, _: PartyId) -> Answer<bool> {
        self.ask("own_record", false)
    }

    async fn open_wallet(
        &self,
        _: PartyId,
        _: MerchantId,
        _: &str,
        evidence: &[String],
    ) -> Answer<WalletId> {
        let signers = evidence.iter().filter(|one| one.starts_with("stf_"));
        let named = (signers.count(), evidence.len());
        assert!(matches!(named, (2, 2) | (0, 1)), "{evidence:?}");
        self.act("open_wallet", "", seed::wallet())
    }

    async fn funds(&self, _: MerchantId, _: Option<WalletId>) -> Answer<Funds> {
        let funds = self.state().funds;
        self.say("funds", funds)
    }

    async fn pay_out(&self, reference: &str, _: MerchantId) -> Answer<()> {
        self.act("pay_out", reference, ())?;
        self.state().funds.unsettled = 0;
        Ok(())
    }

    async fn end_payout(&self, _: MerchantId, destination: &str) -> Answer<bool> {
        let known = self.ask("end_payout_known", true)?;
        self.act("end_payout", destination, known)
    }

    async fn batches(&self, _: MerchantId, _: PartyId, ask: &BatchAsk) -> Answer<Option<Batches>> {
        let known = self.ask("batches_known", true)?;
        self.say("batches", known.then(|| seed::batches(ask)))
    }

    async fn moved(&self, movement: MovementId) -> Answer<Option<Moved>> {
        let moved = self.state().moved.get(&movement.to_string()).cloned();
        self.say("moved", moved)
    }

    async fn related(&self, _: PartyId, _: PartyId) -> Answer<bool> {
        self.ask("related", false)
    }

    async fn quote_refund(&self, order: &RefundOrder) -> Answer<Option<QuoteId>> {
        let good = self.ask("quote_known", true)?;
        let quote = seed::quote();
        self.act(
            "quote_refund",
            &format!("{} {}", order.refund, order.amount),
            good.then_some(quote),
        )
    }

    async fn send_refund(&self, order: &RefundOrder) -> Answer<Option<MovementId>> {
        let good = self.ask("refund_known", true)?;
        let movement = seed::movement(77);
        self.act(
            "send_refund",
            &format!("{} {}", order.refund, order.amount),
            good.then_some(movement),
        )
    }

    async fn charge_customer(
        &self,
        sale: &TillSale,
        _: &Token,
        ask_payer: bool,
    ) -> Answer<Started> {
        let refused = self.ask("charge_refused", false)?;
        let about = format!("{} {} {ask_payer}", sale.key, sale.amount);
        self.act("charge_customer", &about, started(refused, None))
    }

    async fn charged(&self, _: &str) -> Answer<Charge> {
        let charge = self.state().charge;
        self.say("charged", charge)
    }

    async fn start_card(&self, sale: &TillSale) -> Answer<Started> {
        let refused = self.ask("card_refused", false)?;
        let about = format!("{} {}", sale.key, sale.amount + sale.tip);
        self.act("start_card", &about, started(refused, Some("card-1")))
    }

    async fn card(&self, _: &str) -> Answer<CardNews> {
        let card = self.state().card.clone();
        self.say("card", card)
    }

    async fn book_card(&self, key: &str, card_ref: &str, amount: i64) -> Answer<MovementId> {
        self.act(
            "book_card",
            &format!("{key} {card_ref} {amount}"),
            seed::movement(55),
        )
    }

    async fn errand(&self, name: &str, errand: &Errand) -> Answer<()> {
        self.act("errand", &format!("{name} {errand:?}"), ())
    }

    async fn register_paper(&self, paper: &Paper) -> Answer<Authority> {
        let about = format!(
            "{} {} {} {} {:?}",
            paper.id,
            paper.kind,
            paper.number,
            paper.amount.minor_units(),
            paper.corrects
        );
        let authority = Authority {
            number: format!("RA/{}", paper.number),
            signature: Some("signed".to_owned()),
            code: None,
        };
        self.act("register_paper", &about, authority)
    }

    async fn deliver(&self, notice: &Notice) -> Answer<u16> {
        let status = self.state().status;
        self.act(
            "deliver",
            &format!("{} {}", notice.address, notice.content),
            status,
        )
    }

    async fn verifies(&self, _: &str, _: &str, signature: &[u8]) -> Answer<bool> {
        self.say("verifies", signature == b"good")
    }

    async fn poster(
        &self,
        _: &str,
        shown: &str,
        content: &str,
        position: u32,
    ) -> Answer<Option<(FilePart, bool)>> {
        kit_document::filled(&merchants::forms::POSTER, shown).unwrap();
        let part = (position == 0).then(|| (seed::file(content), true));
        self.say("poster", part)
    }

    async fn alert(&self, what: &'static str) {
        self.state().calls.push(format!("alert {what}"));
    }
}

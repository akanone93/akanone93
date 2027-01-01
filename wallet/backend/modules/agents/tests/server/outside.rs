// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The other modules of the tests: answers that a test sets, and what was asked.

use core::future::{Future, ready};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard};

use agents::{
    Answer, Application, Balance, Course, Customer, CustomerBy, Notice, Outside, Purpose, Quote,
    QuoteAsk, Relation, Unanswered, Values,
};
use kit_contract::Principal;
use kit_ids::{ApplicationId, Instant, PartyId, StaffId, WalletId};

use crate::seed;

#[derive(Default)]
pub(crate) struct State {
    /// The last statement as a paper.
    pub(crate) paper: Option<kit_document::Paper>,
    /// Questions that get no answer, by name.
    pub(crate) silent: BTreeSet<&'static str>,
    /// Questions that are answered with the unusual yes: `elsewhere`, `own_record`, `hit`,
    /// `no_right`, `unverified`, `number`, `stale`.
    pub(crate) yes: BTreeSet<&'static str>,
    /// Every call that changes something elsewhere.
    pub(crate) calls: Vec<String>,
    pub(crate) application: Option<Application>,
    pub(crate) balances: BTreeMap<String, i64>,
    pub(crate) wallets: BTreeMap<String, WalletId>,
    pub(crate) score: u32,
    pub(crate) fee: i64,
    pub(crate) values: Option<Values>,
    /// The customer every look-up finds, or nobody.
    pub(crate) customer: Option<PartyId>,
}

#[derive(Clone, Default)]
pub(crate) struct Fake(pub(crate) Arc<Mutex<State>>);

impl Fake {
    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    fn ask<T>(&self, name: &'static str, answer: impl FnOnce(&mut State) -> T) -> Answer<T> {
        let mut state = self.state();
        if state.silent.contains(name) {
            return Err(Unanswered);
        }
        Ok(answer(&mut state))
    }

    fn flag(&self, name: &'static str) -> Answer<bool> {
        self.ask(name, |s| s.yes.contains(name))
    }

    fn told(&self, name: &'static str, what: &str) -> Answer<()> {
        self.ask(name, |s| s.calls.push(format!("{name} {what}")))
    }
}

impl Outside for Fake {
    fn values(&self) -> impl Future<Output = Answer<Values>> + Send {
        ready(self.ask("values", |s| s.values.clone().unwrap_or_else(seed::values)))
    }
    fn application(
        &self,
        _: ApplicationId,
    ) -> impl Future<Output = Answer<Option<Application>>> + Send {
        ready(self.ask("application", |s| s.application))
    }
    fn serves_elsewhere(&self, _: PartyId) -> impl Future<Output = Answer<bool>> + Send {
        ready(self.flag("elsewhere"))
    }
    fn own_record(&self, _: StaffId, _: PartyId) -> impl Future<Output = Answer<bool>> + Send {
        ready(self.flag("own_record"))
    }
    fn screened_clear(&self, _: PartyId) -> impl Future<Output = Answer<bool>> + Send {
        ready(self.flag("hit").map(|hit| !hit))
    }
    fn has_right(&self, _: PartyId, _: &str, _: &str) -> impl Future<Output = Answer<bool>> + Send {
        ready(self.flag("no_right").map(|no| !no))
    }
    fn relate(
        &self,
        relation: Relation,
        from: &str,
        to: &str,
    ) -> impl Future<Output = Answer<()>> + Send {
        ready(self.told("relate", &format!("{relation:?} {from} {to}")))
    }
    fn unrelate(
        &self,
        relation: Relation,
        from: &str,
        to: &str,
    ) -> impl Future<Output = Answer<()>> + Send {
        ready(self.told("unrelate", &format!("{relation:?} {from} {to}")))
    }
    fn registered_number(&self, _: PartyId, _: &str) -> impl Future<Output = Answer<bool>> + Send {
        ready(self.flag("number"))
    }
    fn open_wallet(
        &self,
        owner: &str,
        purpose: Purpose,
        signers: &[String],
    ) -> impl Future<Output = Answer<WalletId>> + Send {
        assert_eq!(signers.len(), 2, "{signers:?}");
        let key = format!("{purpose:?} {owner}");
        let told = self.told("open_wallet", &key);
        ready(told.and_then(|()| {
            self.ask("open_wallet", |s| {
                let next = s.wallets.len() + 1;
                *s.wallets.entry(key).or_insert_with(|| seed::wallet(next))
            })
        }))
    }
    fn restrict(
        &self,
        wallet: WalletId,
        _: Purpose,
        on: bool,
    ) -> impl Future<Output = Answer<()>> + Send {
        ready(self.told("restrict", &format!("{wallet} {on}")))
    }
    fn balance(&self, wallet: WalletId) -> impl Future<Output = Answer<Balance>> + Send {
        ready(self.ask("balance", |s| Balance {
            available_minor: s.balances.get(&wallet.to_string()).copied().unwrap_or(0),
            as_of: seed::now(),
            stale: s.yes.contains("stale"),
        }))
    }
    fn course(&self, _: &str) -> impl Future<Output = Answer<Option<Course>>> + Send {
        ready(self.ask("course", |_| {
            Some(Course {
                version: "v1".to_owned(),
                languages: vec!["en".to_owned()],
                questions: vec!["q1".to_owned()],
            })
        }))
    }
    fn grade(
        &self,
        version: &str,
        _: &[(String, String)],
    ) -> impl Future<Output = Answer<Option<u32>>> + Send {
        ready(self.ask("grade", |s| (version == "v1").then_some(s.score)))
    }
    fn verified_account(&self, _: PartyId, _: &str) -> impl Future<Output = Answer<bool>> + Send {
        ready(self.flag("unverified").map(|no| !no))
    }
    fn end_payout_account(
        &self,
        pass: &Principal,
        destination: &str,
    ) -> impl Future<Output = Answer<Option<Instant>>> + Send {
        let what = format!("{} {destination}", pass.name());
        ready(self.told("settlement", &what).map(|()| Some(seed::now())))
    }
    fn owes(&self, _: PartyId) -> impl Future<Output = Answer<bool>> + Send {
        ready(self.flag("owes"))
    }
    fn notify(&self, party: PartyId, notice: Notice) -> impl Future<Output = Answer<()>> + Send {
        ready(self.told("notify", &format!("{party} {notice:?}")))
    }
    fn customer(&self, _: CustomerBy<'_>) -> impl Future<Output = Answer<Option<Customer>>> + Send {
        ready(self.ask("customer", |s| {
            s.customer.map(|party| Customer {
                party,
                wallet: seed::wallet(50),
                masked: kit_ids::mask_name("Sample Person").unwrap(),
            })
        }))
    }
    fn related(&self, _: PartyId, _: PartyId) -> impl Future<Output = Answer<bool>> + Send {
        ready(self.flag("related"))
    }
    fn report_self_dealing(
        &self,
        a: PartyId,
        c: PartyId,
    ) -> impl Future<Output = Answer<()>> + Send {
        ready(self.told("report", &format!("{a} {c}")))
    }
    fn pay_commission(
        &self,
        payout: &str,
        _: PartyId,
        amount: kit_money::Money,
    ) -> impl Future<Output = Answer<Option<kit_ids::MovementId>>> + Send {
        let told = self.told("pay", &format!("{} {payout}", amount.minor_units()));
        ready(told.map(|()| kit_ids::MovementId::parse("mov_01m8qedc00e008000000000009").ok()))
    }
    fn statement(&self, _: PartyId, content: &str) -> impl Future<Output = Answer<String>> + Send {
        // The program adds the name; the form knows everything else.
        let named = content.replacen('{', "{\"agent\":\"A\",", 1);
        let paper = kit_document::filled(&agents::forms::COMMISSION, &named).unwrap();
        self.state().paper = Some(paper);
        ready(self.ask("statement", |_| "agt_01m8qedc00e008000000000001".to_owned()))
    }
    fn review(&self, look: &agents::Look) -> impl Future<Output = Answer<()>> + Send {
        // The queue of staff takes only what an ID names.
        assert!(
            kit_contract::EntityRef::parse(&look.about).is_ok(),
            "{look:?}"
        );
        assert!(kit_contract::Code::parse(look.reason).is_ok(), "{look:?}");
        ready(self.told("review", &look.finding))
    }
    fn keep_payer(
        &self,
        _: &kit_contract::PersonalText,
        _: &str,
        _: &kit_contract::PersonalText,
    ) -> impl Future<Output = Answer<String>> + Send {
        ready(
            self.told("payer", "kept")
                .map(|()| "xac_01m8qedc00e008000000000009".to_owned()),
        )
    }
    fn shares_number(
        &self,
        _: PartyId,
        _: &[PartyId],
    ) -> impl Future<Output = Answer<bool>> + Send {
        ready(self.flag("shares_number"))
    }
    fn credit_commission(
        &self,
        application: ApplicationId,
        _: PartyId,
        _: kit_ids::OutletId,
    ) -> impl Future<Output = Answer<Option<agents::Credit>>> + Send {
        let told = self.told("credit", &application.to_string());
        ready(told.map(|()| {
            let movement = kit_ids::MovementId::parse("mov_01m8qedc00e008000000000007").ok()?;
            Some(agents::Credit {
                movement,
                gross_minor: 200,
                tax_minor: 20,
            })
        }))
    }
    fn use_payer_code(
        &self,
        _: &str,
        _: PartyId,
        code: &kit_contract::Token,
    ) -> impl Future<Output = Answer<bool>> + Send {
        let right = code.as_str() == "123456";
        ready(self.told("code", "used").map(|()| right))
    }
    fn send_balance(
        &self,
        reference: &str,
        _: PartyId,
        _: kit_ids::OutletId,
    ) -> impl Future<Output = Answer<bool>> + Send {
        ready(self.told("balance_sent", reference).map(|()| true))
    }
    fn open_case(&self, reference: &str, _: PartyId) -> impl Future<Output = Answer<()>> + Send {
        ready(self.told("case", reference))
    }
    fn pay_out(
        &self,
        order: &agents::PayOut,
    ) -> impl Future<Output = Answer<agents::PayOutcome>> + Send {
        let wallet = order.wallet.to_string();
        let what = format!("{wallet} {} {}", order.account, order.amount.minor_units());
        let told = self.told("pay_out", &what);
        ready(told.and_then(|()| {
            self.ask("pay_out", |s| {
                if s.yes.contains("payout_fails") {
                    return agents::PayOutcome::Failed;
                }
                s.balances.insert(wallet.clone(), 0);
                let number = s.calls.len();
                let id = format!("mov_01m8qedc00e0080000000{number:05}");
                agents::PayOutcome::Paid(kit_ids::MovementId::parse(&id).unwrap())
            })
        }))
    }
    fn close_wallet(&self, wallet: WalletId) -> impl Future<Output = Answer<bool>> + Send {
        ready(self.told("close", &wallet.to_string()).map(|()| true))
    }
    fn quote(&self, ask: QuoteAsk) -> impl Future<Output = Answer<Option<Quote>>> + Send {
        let told = self.told("quote", &format!("{} {}", ask.from, ask.amount_minor));
        ready(told.and_then(|()| {
            self.ask("quote", |s| {
                Some(Quote {
                    id: if ask.service == agents::Service::Float {
                        "qte_01m8qedc00e008000000000077".to_owned()
                    } else {
                        format!("qte_01m8qedc00e008{:012}", s.calls.len())
                    },
                    commission_minor: 10,
                    commission_tax_minor: 1,
                    fee_minor: s.fee,
                    tax_minor: 0,
                })
            })
        }))
    }
}

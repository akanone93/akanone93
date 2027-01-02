// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The tests' own `wallets`, `movement`, `parties` and configuration. Money moves only here,
//! once for each key, and never below zero.

use core::sync::atomic::{AtomicBool, Ordering};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard};

use crate::insurer_fake::Insurer;
use jiff::civil::{Date, Weekday, date};
use kit_ids::{
    Masked, MovementId, PartyId, PrivateTextId, QuoteId, SavingsGroupId, SavingsId, WalletId,
};
use kit_money::{Currency, Money};
use savings::HoldingTransaction;
use savings::{
    Answer, Cancellation, ClaimFacts, ClaimSent, Cover, DayCount, GroupSettings, Holding,
    InsuranceProduct, Mandate, Moved, Offer, Outside, ProductTerms, Protection, ProviderState,
    Settings, Tier, Transfer, Unanswered, WalletFacts, WalletRole,
};

pub(crate) const ME: &str = "pty_01jv000000e00800000000000a";
pub(crate) const OTHER: &str = "pty_01jv000000e00800000000000g";

pub(crate) fn wallet(end: &str) -> WalletId {
    WalletId::parse(&format!("wal_01m8qedc00e0080000000000{end}")).unwrap()
}

pub(crate) fn party(text: &str) -> PartyId {
    PartyId::parse(text).unwrap()
}

pub(crate) fn xaf(units: i64) -> Money {
    Money::new(Currency::parse("XAF").unwrap(), units)
}

pub(crate) struct State {
    pub(crate) today: Date,
    pub(crate) settings: Settings,
    pub(crate) wallets: BTreeMap<String, WalletFacts>,
    pub(crate) moved: BTreeMap<String, (Transfer, Moved)>,
    pub(crate) pots: BTreeMap<String, WalletId>,
    pub(crate) mandates: BTreeMap<[u8; 16], Mandate>,
    pub(crate) wards: BTreeSet<(String, String)>,
    pub(crate) reserved: BTreeSet<String>,
    pub(crate) provider: BTreeMap<String, ProviderState>,
    pub(crate) provider_answer: ProviderState,
    pub(crate) provider_closed: BTreeSet<String>,
    pub(crate) staff: BTreeSet<String>,
    pub(crate) closings: BTreeMap<(String, String), i64>,
    pub(crate) quotes: usize,
    pub(crate) refuse_moves: bool,
    /// A stop order refuses every movement.
    pub(crate) stopped: bool,
    /// Whether the PIN was given in the USSD session.
    pub(crate) ussd_pin: bool,
    pub(crate) barred: BTreeSet<String>,
    pub(crate) insurer: crate::insurer_fake::Insurer,
    serial: u64,
}

impl State {
    pub(crate) fn add_wallet(&mut self, id: WalletId, owner: &str, role: WalletRole, money: i64) {
        let facts = WalletFacts {
            owner: party(owner),
            role,
            currency: xaf(0).currency(),
            booked: xaf(money),
            available: xaf(money),
            can_receive: true,
        };
        self.wallets.insert(id.to_string(), facts);
    }

    fn next(&mut self, prefix: &str) -> String {
        self.serial += 1;
        format!("{prefix}_01m8qedc00e008000000{:06}", self.serial)
    }

    pub(crate) fn balance(&self, id: WalletId) -> i64 {
        self.wallets[&id.to_string()].booked.minor_units()
    }

    pub(crate) fn add_money(&mut self, id: WalletId, units: i64) {
        let facts = self.wallets.get_mut(&id.to_string()).unwrap();
        let sum = facts.booked.minor_units() + units;
        facts.booked = Money::new(facts.currency, sum);
        facts.available = facts.booked;
    }

    fn carry_out(&mut self, transfer: &Transfer) -> Moved {
        let amount = transfer.amount.minor_units();
        let short = transfer
            .from
            .is_some_and(|from| self.balance(from) < amount);
        if self.stopped {
            return Moved::Stopped;
        }
        if short || self.refuse_moves {
            return Moved::Refused;
        }
        if let Some(from) = transfer.from {
            self.add_money(from, -amount);
        }
        if let Some(to) = transfer.to {
            let gross = transfer.interest.minor_units() - transfer.tax.minor_units();
            self.add_money(to, amount + gross);
        }
        Moved::Done(MovementId::parse(&self.next("mov")).unwrap())
    }
}

pub(crate) struct Fake {
    state: Mutex<State>,
    /// Submits are carried out, but their answer is lost.
    pub(crate) deaf: AtomicBool,
}

fn terms(product: &str) -> ProductTerms {
    let tier = Tier {
        code: "all".to_owned(),
        from: 0,
        to: None,
        rate_ppm: 45_000,
    };
    ProductTerms {
        product: product.to_owned(),
        version: 1,
        from: date(2020, 1, 1),
        until: None,
        currency: xaf(0).currency(),
        day_count: DayCount::Actual365,
        tiers: vec![tier],
        tax_ppm: 50_000,
        islamic: false,
        minimum: 1000,
        maximum: 1_000_000_000,
        term_days: vec![1, 30, 90, 365],
        early_rate_ppm: 10_000,
        partial_allowed: false,
        protection: Some(Protection {
            text_code: "sample".to_owned(),
            limit: Some(xaf(5000)),
        }),
    }
}

impl Default for Fake {
    fn default() -> Self {
        let settings = Settings {
            holding_max_age_days: 7,
            arranger_code: "sample".to_owned(),
            complaint_code: "sample".to_owned(),
            claim_enquiry_hours: 6,
            groups: GroupSettings {
                max_members: 100,
                forming_days: 30,
                invitation_days: 7,
                approval_hours: 72,
                officer_waiting_days: 7,
                balance_max: 1_000_000_000,
            },
            max_goals: 10,
            rule_failure_limit: 3,
            exit_delay_hours: 24,
            forecast_window_days: 90,
            connected: false,
            cooling_off_days: 0,
            rate_notice_days: 30,
            terms: vec![terms("sample"), terms("other")],
        };
        let mut state = State {
            today: date(2026, 12, 1),
            settings,
            wallets: BTreeMap::new(),
            moved: BTreeMap::new(),
            pots: BTreeMap::new(),
            mandates: BTreeMap::new(),
            wards: BTreeSet::new(),
            reserved: BTreeSet::new(),
            provider: BTreeMap::new(),
            provider_answer: ProviderState::Open,
            provider_closed: BTreeSet::new(),
            staff: BTreeSet::new(),
            closings: BTreeMap::new(),
            quotes: 0,
            refuse_moves: false,
            stopped: false,
            ussd_pin: false,
            barred: BTreeSet::new(),
            insurer: crate::insurer_fake::Insurer::default(),
            serial: 100,
        };
        state.add_wallet(wallet("01"), ME, WalletRole::Own, 100_000);
        state.add_wallet(wallet("02"), ME, WalletRole::Own, 100_000);
        state.add_wallet(wallet("99"), OTHER, WalletRole::Own, 100_000);
        Self {
            state: Mutex::new(state),
            deaf: AtomicBool::new(false),
        }
    }
}

impl Fake {
    /// An answer of the insurer to a question; none while it is silent.
    fn heard<T>(&self, ask: impl FnOnce(&Insurer) -> T) -> Answer<T> {
        let state = self.state();
        if state.insurer.silent {
            return Err(Unanswered);
        }
        Ok(ask(&state.insurer))
    }

    /// A change at the insurer: carried out, also where the answer is lost.
    fn changed<T>(&self, change: impl FnOnce(&mut Insurer) -> T) -> Answer<T> {
        let mut state = self.state();
        let answer = change(&mut state.insurer);
        if state.insurer.silent || state.insurer.loses_answers {
            return Err(Unanswered);
        }
        Ok(answer)
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Outside for Fake {
    async fn private_pages(&self, _: PartyId) -> Answer<bool> {
        Ok(self.state().ussd_pin)
    }

    async fn ussd_pin(&self, _: PartyId, _: kit_ids::ApprovalId, _: &str) -> Answer<bool> {
        Ok(self.state().ussd_pin)
    }

    fn settings(&self) -> Settings {
        self.state().settings.clone()
    }

    fn today(&self) -> Date {
        self.state().today
    }

    fn business_day(&self, date: Date) -> bool {
        !matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday)
    }

    async fn wallet(&self, id: WalletId) -> Answer<Option<WalletFacts>> {
        Ok(self.state().wallets.get(&id.to_string()).copied())
    }

    async fn closing_balance(&self, id: WalletId, day: Date) -> Answer<Money> {
        if self.deaf.load(Ordering::SeqCst) {
            return Err(Unanswered);
        }
        let state = self.state();
        let kept = state.closings.get(&(id.to_string(), day.to_string()));
        Ok(kept.map_or_else(|| xaf(state.balance(id)), |units| xaf(*units)))
    }

    async fn reserve(&self, transfer: &Transfer) -> Answer<bool> {
        let mut state = self.state();
        state.reserved.insert(transfer.key.clone());
        Ok(!state.refuse_moves)
    }

    async fn release(&self, key: &str) -> Answer<()> {
        self.state().reserved.remove(key);
        Ok(())
    }

    async fn provider_open(&self, id: SavingsId, _: Money) -> Answer<ProviderState> {
        let mut state = self.state();
        let answer = state.provider_answer;
        state.provider.entry(id.to_string()).or_insert(answer);
        if self.deaf.load(Ordering::SeqCst) {
            return Err(Unanswered);
        }
        Ok(state.provider[&id.to_string()])
    }

    async fn provider_get(&self, id: SavingsId) -> Answer<ProviderState> {
        if self.deaf.load(Ordering::SeqCst) {
            return Err(Unanswered);
        }
        let state = self.state();
        let kept = state.provider.get(&id.to_string()).copied();
        Ok(kept.unwrap_or(ProviderState::Absent))
    }

    async fn provider_close(&self, _: SavingsId, _: Money, key: &str) -> Answer<ProviderState> {
        if self.deaf.load(Ordering::SeqCst) {
            return Err(Unanswered);
        }
        self.state().provider_closed.insert(key.to_owned());
        Ok(ProviderState::Closed)
    }

    async fn certificate(&self, id: SavingsId, _: PartyId, content: &str) -> Answer<[u8; 16]> {
        // The program adds the name; the form knows everything else.
        let named = content.replacen('{', "{\"holder\":\"A\",", 1);
        kit_document::filled(&savings::forms::CERTIFICATE, &named).unwrap();
        Ok(id.to_bytes())
    }

    async fn tell_staff(&self, id: SavingsId) -> Answer<()> {
        self.state().staff.insert(id.to_string());
        Ok(())
    }

    async fn open_pot(&self, goal: SavingsId, owner: PartyId, _: Currency) -> Answer<WalletId> {
        let mut state = self.state();
        if let Some(pot) = state.pots.get(&goal.to_string()) {
            return Ok(*pot);
        }
        let pot = WalletId::parse(&state.next("wal")).unwrap();
        state.add_wallet(pot, &owner.to_string(), WalletRole::Pot, 0);
        state.pots.insert(goal.to_string(), pot);
        Ok(pot)
    }

    async fn close_pot(&self, pot: WalletId) -> Answer<bool> {
        Ok(self.state().balance(pot) == 0)
    }

    async fn may_act(&self, actor: PartyId, holder: PartyId) -> Answer<bool> {
        let pair = (actor.to_string(), holder.to_string());
        Ok(self.state().wards.contains(&pair))
    }

    async fn quote(&self, _: &Transfer) -> Answer<Option<QuoteId>> {
        let mut state = self.state();
        state.quotes += 1;
        Ok(Some(
            QuoteId::parse("qte_01m8qedc00e008000000000001").unwrap(),
        ))
    }

    async fn outcome(&self, key: &str) -> Answer<Option<Moved>> {
        Ok(self.state().moved.get(key).map(|(_, end)| *end))
    }

    async fn submit(&self, transfer: &Transfer) -> Answer<Moved> {
        let mut state = self.state();
        let end = match state.moved.get(&transfer.key) {
            Some((_, end)) => *end,
            None => {
                let end = state.carry_out(transfer);
                state
                    .moved
                    .insert(transfer.key.clone(), (transfer.clone(), end));
                end
            }
        };
        if self.deaf.load(Ordering::SeqCst) {
            return Err(Unanswered);
        }
        Ok(end)
    }

    async fn put_mandate(&self, mandate: &Mandate) -> Answer<bool> {
        self.state().mandates.insert(mandate.id, mandate.clone());
        Ok(true)
    }

    async fn end_mandate(&self, id: [u8; 16]) -> Answer<()> {
        self.state().mandates.remove(&id);
        Ok(())
    }

    async fn may_take_part(&self, party: PartyId) -> Answer<bool> {
        Ok(!self.state().barred.contains(&party.to_string()))
    }

    async fn open_group_wallet(&self, id: SavingsGroupId, _: Currency) -> Answer<WalletId> {
        let mut state = self.state();
        let key = id.to_string();
        if let Some(wallet) = state.pots.get(&key) {
            return Ok(*wallet);
        }
        let wallet = WalletId::parse(&state.next("wal")).unwrap();
        let owner = ME;
        state.add_wallet(wallet, owner, WalletRole::Other, 0);
        state.pots.insert(key, wallet);
        Ok(wallet)
    }

    async fn masked_names(&self, parties: &[PartyId]) -> Answer<Vec<Option<Masked>>> {
        Ok(parties.iter().map(|_| None).collect())
    }

    async fn own_wallet(&self, party: PartyId, _: Currency) -> Answer<Option<WalletId>> {
        let state = self.state();
        let found = state
            .wallets
            .iter()
            .find(|(_, facts)| facts.owner == party && facts.role == WalletRole::Own);
        Ok(found.map(|(id, _)| WalletId::parse(id).unwrap()))
    }

    async fn owns_text(&self, _: PartyId, text: PrivateTextId) -> Answer<bool> {
        Ok(!text.to_string().ends_with("99"))
    }

    async fn holdings(&self, party: PartyId) -> Answer<Vec<Holding>> {
        let mine = Holding {
            provider: "sample".to_owned(),
            instrument: "sample".to_owned(),
            quantity: "60.000000000000".to_owned(),
            value: xaf(5000),
            value_date: date(2026, 1, 1),
            source: "sample".to_owned(),
            documents: vec!["00000000-0000-4000-8000-000000000001".to_owned()],
        };
        Ok((party.to_string() == ME)
            .then_some(mine)
            .into_iter()
            .collect())
    }

    async fn holding_transactions(&self, party: PartyId) -> Answer<Vec<HoldingTransaction>> {
        let mine = HoldingTransaction {
            provider: "sample".to_owned(),
            instrument: "sample".to_owned(),
            kind: "buy".to_owned(),
            traded_on: date(2026, 1, 1),
            quantity: "60.000000000000".to_owned(),
            amount: xaf(5000),
            documents: Vec::new(),
        };
        Ok((party.to_string() == ME)
            .then_some(mine)
            .into_iter()
            .collect())
    }

    async fn owns_document(&self, _: PartyId, document: &str) -> Answer<bool> {
        Ok(!document.ends_with("99"))
    }

    async fn insurance_products(&self) -> Answer<Vec<InsuranceProduct>> {
        self.heard(|i| i.products.clone())
    }

    async fn insurance_quote(
        &self,
        _: &str,
        _: &str,
        _: PartyId,
        _: Option<PrivateTextId>,
    ) -> Answer<Option<Offer>> {
        self.heard(|i| Some(i.offer.clone()))
    }

    async fn insurance_buy(&self, id: SavingsId, _: &str, _: PartyId) -> Answer<Cover> {
        self.changed(|i| i.buy(id))
    }

    async fn insurance_get(&self, id: SavingsId) -> Answer<Cover> {
        self.heard(|i| i.get(id))
    }

    async fn insurance_premium(
        &self,
        id: SavingsId,
        due: Date,
        _: Money,
        key: &str,
    ) -> Answer<Cover> {
        self.changed(|i| i.premium(id, due, key))
    }

    async fn insurance_cancel(&self, id: SavingsId, _: Date) -> Answer<Cancellation> {
        self.changed(|i| i.cancel(id))
    }

    async fn insurance_file(&self, claim: &ClaimSent) -> Answer<()> {
        self.changed(|i| i.file(&claim.claim))
    }

    async fn insurance_add(&self, claim: &ClaimSent) -> Answer<()> {
        self.changed(|i| {
            i.added.insert(format!("{} {}", claim.claim, claim.answers));
        })
    }

    async fn insurance_claim(&self, claim: &str) -> Answer<ClaimFacts> {
        self.heard(|i| i.claim(claim))
    }
}

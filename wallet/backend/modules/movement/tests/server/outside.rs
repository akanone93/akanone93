// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The parts that the engine does not own, as a test can change them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use kit_contract::{Confirmation, Refused};
use kit_db::{DbError, Tx, Work};
use kit_errors::GeneralError;
use kit_ids::{Instant, MandateId, PartyId, WalletId};
use kit_money::{Currency, Money};
use ledger::LedgerEvent;
use movement::{
    Configuration, Directory, EndedNote, Ends, EndsPage, Gone, MandateGuard, NoAnswer, PinCheck,
    Rules, Screened, Screening, SealedPin, WalletFacts,
};
use pricing_limits as pricing;

use crate::world::{etb, pcode};

pub(crate) struct Silent;

impl ledger::Outbox for Silent {
    fn write<'t>(&'t self, _: &'t mut Tx<'_>, _: LedgerEvent) -> Work<'t, (), DbError> {
        Box::pin(async { Ok(()) })
    }
}

impl wallets::Outbox for Silent {
    fn write<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: String,
        _: wallets::WalletEvent,
    ) -> Work<'t, (), DbError> {
        Box::pin(async { Ok(()) })
    }
}

/// The parts that the engine does not own, changeable by a test.
#[derive(Default)]
pub(crate) struct Outside {
    /// The discount of the operator in parts per million; 0 for none agreed.
    pub(crate) discount_ppm: AtomicU32,
    /// Payees, gate and connector of money sent out.
    pub(crate) sea: Arc<crate::sea::Sea>,
    pub(crate) rules: Mutex<BTreeMap<&'static str, Rules>>,
    /// `merchant.refundPeriod`; none for no refunds.
    pub(crate) refund_period: Mutex<Option<i64>>,
    /// The approval rules of every type, and what is barred.
    pub(crate) approval: Mutex<Vec<movement::ApprovalRule>>,
    pub(crate) barred: Mutex<movement::Barred>,
    /// What the risk side says about two parties.
    pub(crate) hint: Mutex<Option<String>>,
    pub(crate) wallets: Mutex<BTreeMap<[u8; 16], WalletFacts>>,
    /// 0 clear, 1 refused, 2 no answer.
    pub(crate) screen: AtomicU8,
    pub(crate) screened: AtomicU32,
    /// How many of these were started by a program.
    pub(crate) by_program: AtomicU32,
    /// 0 today, 1 the next day, 2 no answer, 3 a day that has passed.
    pub(crate) calendar: AtomicU8,
    /// The network that the calendar was asked about last.
    pub(crate) asked_network: Mutex<String>,
    /// The script of the fake PIN service; while there is none, it does not answer.
    pub(crate) pin_service: Mutex<Option<pin_fake::PinFake>>,
    /// Whether the guard does not answer, and the mandates that it has ended.
    pub(crate) guard_down: AtomicBool,
    pub(crate) guard_ended: Mutex<Vec<MandateId>>,
    /// The stream of ends, whether it does not answer, and what it was last asked for.
    pub(crate) ends: Mutex<Vec<EndedNote>>,
    pub(crate) deaf: AtomicBool,
    pub(crate) asked_after: Mutex<Vec<Option<String>>>,
    /// Second persons: the owner and who may decide for them.
    pub(crate) guardians: Mutex<BTreeSet<(PartyId, PartyId)>>,
    /// Companies for which this person alone is enough.
    pub(crate) alone: Mutex<BTreeSet<(PartyId, PartyId)>>,
    /// What users of companies have signed, by their key.
    pub(crate) signed: Mutex<BTreeMap<String, Signature>>,
    /// For whom a person may be asked to decide.
    pub(crate) asks: Mutex<BTreeMap<PartyId, movement::Asks>>,
    /// The mandates of companies that the guard has entered.
    pub(crate) entered: Mutex<Vec<(MandateId, usize)>>,
}

impl Configuration for Outside {
    fn rules(&self, movement_type: &str, _: Currency) -> Option<Rules> {
        let mut rules = self.rules.lock().unwrap().get(movement_type).cloned()?;
        rules.approvals.clone_from(&self.approval.lock().unwrap());
        rules.barred.clone_from(&self.barred.lock().unwrap());
        Some(rules)
    }

    fn execution_day(
        &self,
        network: &str,
        _: Currency,
        _: kit_ids::Instant,
    ) -> Option<movement::ExecutionDay> {
        network.clone_into(&mut self.asked_network.lock().unwrap());
        let on = |date| movement::ExecutionDay::On(kit_ids::BusinessDate::parse(date).unwrap());
        match self.calendar.load(Ordering::SeqCst) {
            0 => Some(movement::ExecutionDay::Today),
            1 => Some(on("2026-03-11")),
            3 => Some(on("2026-03-09")),
            _ => None,
        }
    }

    fn pending_notice_ms(&self) -> i64 {
        // Below its bound, which the engine keeps.
        1
    }

    fn submit_wait_ms(&self) -> u64 {
        if self.screen.load(Ordering::SeqCst) == 3 {
            1_000
        } else {
            20_000
        }
    }

    fn service(
        &self,
        module: &str,
        kind: &str,
        partner: &str,
        _: Currency,
    ) -> Option<movement::ServiceRules> {
        if (module, kind) == ("cards", "card_withdrawal") && partner == crate::fixtures::PARTNER {
            return Some(movement::ServiceRules {
                name: "Cash Machine".to_owned(),
                account: "PN-0002".to_owned(),
                // Past the real clock of the database, as the deadline of money sent out.
                lifetime_ms: 4_000 * 24 * 3_600_000,
                most_captures: 1,
            });
        }
        (module == "savings" && partner == crate::fixtures::PARTNER).then(|| {
            movement::ServiceRules {
                name: "Insurer One Cooperative Society".to_owned(),
                account: "PN-0001".to_owned(),
                // Past the real clock of the database, as the deadline of money sent out.
                lifetime_ms: 400 * 24 * 3_600_000,
                most_captures: 3,
            }
        })
    }

    fn exchange(&self, from: Currency, to: Currency) -> Option<movement::ExchangeRules> {
        (from == etb() && to == crate::fixtures::usd()).then(crate::fixtures::terms)
    }

    fn refund_period_ms(&self, _: Currency) -> Option<i64> {
        *self.refund_period.lock().unwrap()
    }

    fn claim_lifetime(&self, _: Currency) -> Option<i64> {
        Some(7 * 24 * 3_600_000)
    }

    fn sending(&self, _: &str, _: Currency) -> Option<movement::SendRules> {
        Some(self.sea.rules.lock().unwrap().clone())
    }

    fn discount(&self, _: &str, _: Currency) -> Option<kit_money::Ppm> {
        let parts = self.discount_ppm.load(Ordering::SeqCst);
        (parts > 0).then(|| kit_money::Ppm::new(i32::try_from(parts).unwrap()).unwrap())
    }
}

impl Directory for Outside {
    fn wallet<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        wallet: WalletId,
    ) -> Work<'t, Option<WalletFacts>, DbError> {
        let found = self
            .wallets
            .lock()
            .unwrap()
            .get(&wallet.to_bytes())
            .cloned();
        Box::pin(async move { Ok(found) })
    }

    fn agent<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        float: WalletId,
        agent: PartyId,
    ) -> Work<'t, Option<pricing::LimitSide>, DbError> {
        let wallets = self.wallets.lock().unwrap();
        let found = wallets.get(&float.to_bytes()).cloned();
        let found = found.filter(|facts| facts.owner == agent);
        Box::pin(async move { Ok(found.map(|facts| facts.limits)) })
    }

    fn asks<'t>(&'t self, _: &'t mut Tx<'_>, person: PartyId) -> Work<'t, movement::Asks, DbError> {
        let asks = self.asks.lock().unwrap().get(&person).cloned();
        Box::pin(async move { Ok(asks.unwrap_or_default()) })
    }

    fn may_decide<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        owner: PartyId,
        rule: &'t str,
        person: PartyId,
    ) -> Work<'t, bool, DbError> {
        let list = if rule == movement::COMPANY_ALONE {
            &self.alone
        } else {
            &self.guardians
        };
        let may = list.lock().unwrap().contains(&(owner, person));
        Box::pin(async move { Ok(may) })
    }
}

impl Outside {
    /// Notes that something has ended at this moment.
    pub(crate) fn end_of(&self, gone: Gone) {
        let now = kit_ids::Clock::now(&kit_ids::SystemClock).unix_millis();
        let at = Instant::from_unix_millis(now).unwrap();
        self.ends.lock().unwrap().push(EndedNote { gone, at });
    }
}

impl Ends for Outside {
    fn since<'a>(&'a self, after: Option<&'a str>) -> Work<'a, EndsPage, NoAnswer> {
        self.asked_after
            .lock()
            .unwrap()
            .push(after.map(str::to_owned));
        let all = self.ends.lock().unwrap();
        let from = after.map_or(0, |text| text.parse::<usize>().unwrap());
        let page = EndsPage {
            ended: all[from.min(all.len())..].to_vec(),
            position: all.len().to_string(),
            more: false,
        };
        let deaf = self.deaf.load(Ordering::SeqCst);
        Box::pin(async move { if deaf { Err(NoAnswer) } else { Ok(page) } })
    }
}

impl Screening for Outside {
    fn screen_program<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        _: kit_ids::MovementId,
        (source, destination): (PartyId, PartyId),
        amount: Money,
    ) -> Work<'t, Screened, DbError> {
        self.by_program.fetch_add(1, Ordering::SeqCst);
        self.screen(tx, source, destination, amount)
    }

    fn screen<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: PartyId,
        _: PartyId,
        _: Money,
    ) -> Work<'t, Screened, DbError> {
        if self.screen.load(Ordering::SeqCst) == 3 {
            return Box::pin(std::future::pending());
        }
        self.screened.fetch_add(1, Ordering::SeqCst);
        let answer = match self.screen.load(Ordering::SeqCst) {
            0 => Screened::Clear,
            1 => Screened::Refused,
            _ => Screened::Missing,
        };
        Box::pin(async move { Ok(answer) })
    }

    fn risk_hint<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: PartyId,
        _: PartyId,
    ) -> Work<'t, Option<String>, DbError> {
        let hint = self.hint.lock().unwrap().clone();
        Box::pin(async move { Ok(hint) })
    }

    fn screen_payee<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: PartyId,
        _: kit_ids::OutsideAccountId,
        _: Money,
    ) -> Work<'t, Screened, DbError> {
        let answer = match self.screen.load(Ordering::SeqCst) {
            0 => Screened::Clear,
            1 => Screened::Refused,
            _ => Screened::Missing,
        };
        Box::pin(async move { Ok(answer) })
    }
}

/// The charge of a p2p transfer: a fixed fee paid by the sender and a tax of 15 % on it.
pub(crate) fn rules(fee: i64, daily: i64) -> [Rules; 2] {
    rules_with(fee, daily, None)
}

/// The same rules, with the most that a person may receive in a day.
pub(crate) fn rules_with(fee: i64, daily: i64, incoming: Option<i64>) -> [Rules; 2] {
    rules_giving(fee, daily, incoming, pricing::GiveBack::Full)
}

/// The same rules with this rule for what goes back of the charges.
#[expect(clippy::too_many_lines, reason = "one set of rules, read as a whole")]
pub(crate) fn rules_giving(
    fee: i64,
    daily: i64,
    incoming: Option<i64>,
    give_back: pricing::GiveBack,
) -> [Rules; 2] {
    let tax = pricing::Tax {
        code: pcode("service"),
        place: pricing::PlaceMark::Home,
        when: pricing::Condition::always(),
        base: pricing::TaxBase::Fee,
        value: pricing::TaxValue::Share(kit_money::Ppm::new(150_000).unwrap()),
        threshold: Vec::new(),
        payer: pricing::TaxPayer::PayerOfFee,
        account: pcode("2500"),
    };
    let zone = pricing::LocalZone::with_rule("<+03>-3").unwrap();
    let home = pricing::PlaceRules {
        zone,
        taxes: vec![tax],
        limits: Vec::new(),
        fees_max: Vec::new(),
        fees_not_above: Vec::new(),
        increase_notice_days: 45,
        raise_delay_hours: 24,
    };
    let calendar = pricing::Calendar::new(home.zone.clone(), 1).unwrap();
    let packs = pricing::Packs::new(pcode("XT"), BTreeMap::from([(pcode("XT"), home)])).unwrap();
    let texts =
        |list: &[&str]| -> BTreeSet<pricing::Code> { list.iter().copied().map(pcode).collect() };
    let allowed: Vec<pricing::Allowed> = [
        "network_debit",
        "p2p_transfer",
        "own_transfer",
        "savings_contribution",
        "savings_withdrawal",
        "bank_transfer_out",
        "instant_out",
        "bill_payment",
        "prepaid_purchase",
        "airtime_purchase",
        "partner_payment",
        "card_withdrawal",
        "claim_transfer",
        "merchant_payment",
        "refund",
    ]
    .into_iter()
    .map(|kind| pricing::Allowed {
        movement_type: pcode(kind),
        currency: etb(),
        received_currency: None,
        channels: texts(&["app"]),
        roles: texts(&["customer"]),
        levels: texts(&["level2"]),
        amounts: (1, 1_000_000_000),
    })
    // At the counter of an agent, whose float pays, or is paid by the customer.
    .chain(
        [
            ("cash_in", "agent"),
            ("float_transfer", "agent"),
            ("bill_payment", "agent"),
            ("claim_transfer", "agent"),
            ("cash_out", "customer"),
        ]
        .map(|(kind, role)| pricing::Allowed {
            movement_type: pcode(kind),
            currency: etb(),
            received_currency: None,
            channels: texts(&["outlet"]),
            roles: texts(&[role]),
            levels: texts(&["level2"]),
            amounts: (1, 1_000_000_000),
        }),
    )
    .chain([
        pricing::Allowed {
            movement_type: pcode("remit_out"),
            currency: etb(),
            received_currency: Some(crate::fixtures::usd()),
            channels: texts(&["app"]),
            roles: texts(&["customer"]),
            levels: texts(&["level2"]),
            amounts: (1, 1_000_000_000),
        },
        pricing::Allowed {
            movement_type: pcode("fx_conversion"),
            currency: etb(),
            received_currency: Some(crate::fixtures::usd()),
            channels: texts(&["app"]),
            roles: texts(&["customer"]),
            levels: texts(&["level2"]),
            amounts: (1, 1_000_000_000),
        },
    ])
    .collect();
    let rule = |name: &str, kind: &str, charges| pricing::FeeRule {
        code: pcode(name),
        currency: etb(),
        when: pricing::Condition::is(
            pricing::CodeField::MovementType,
            if kind == "p2p_transfer" {
                vec![
                    pcode(kind),
                    pcode("bank_transfer_out"),
                    pcode("instant_out"),
                    pcode("network_debit"),
                    pcode("bill_payment"),
                    pcode("prepaid_purchase"),
                    pcode("partner_payment"),
                    pcode("card_withdrawal"),
                    pcode("claim_transfer"),
                    pcode("cash_out"),
                    pcode("remit_out"),
                ]
            } else {
                vec![pcode(kind)]
            },
        ),
        charges,
        free: None,
        give_back,
    };
    let charge = pricing::Charge {
        code: pcode("transfer_fee"),
        tariff: pricing::Tariff {
            kind: pricing::TariffKind::Fixed(fee),
            minimum: None,
            maximum: None,
        },
        payer: pricing::ChargePayer::One(pricing::Payer::Source),
    };
    let shop_charge = charge.clone();
    let effective_from = Instant::parse("2026-01-01T00:00:00.000Z").unwrap();
    let schedule = pricing::FeeSchedule {
        code: pcode("fees"),
        version: 1,
        effective_from,
        rules: vec![
            rule("p2p", "p2p_transfer", vec![charge]),
            rule("own", "own_transfer", Vec::new()),
            rule("goal-in", "savings_contribution", Vec::new()),
            rule("goal-out", "savings_withdrawal", Vec::new()),
            rule("airtime", "airtime_purchase", Vec::new()),
            rule("fx", "fx_conversion", Vec::new()),
            rule(
                "shop",
                "merchant_payment",
                vec![pricing::Charge {
                    payer: pricing::ChargePayer::One(pricing::Payer::Receiver),
                    ..shop_charge
                }],
            ),
            rule("refund", "refund", Vec::new()),
            rule("cash-in", "cash_in", Vec::new()),
            rule("float", "float_transfer", Vec::new()),
        ],
    };
    let fees = pricing::CheckedFees::check(schedule, &allowed, &packs).unwrap();
    let limit = pricing::Limit {
        code: pcode("daily"),
        measure: pricing::Measure::Amount,
        scope: pricing::Scope::Party,
        side: pricing::Side::Source,
        period: pricing::Period::Day,
        group: pricing::Group {
            code: pcode("all"),
            movement_types: None,
        },
        when: pricing::Condition::always(),
        minimum: None,
        maximum: Some(daily),
        currency: Some(etb()),
        effect: pricing::Effect::Refuse,
        owner: pricing::Owner::Institution,
        frees_on_return: true,
        hours: None,
    };
    let mut limits = vec![limit.clone()];
    if let Some(most) = incoming {
        limits.push(pricing::Limit {
            code: pcode("incoming"),
            side: pricing::Side::Receiver,
            maximum: Some(most),
            ..limit
        });
    }
    let set = pricing::LimitSet {
        code: pcode("limits"),
        version: 1,
        effective_from,
        limits,
        own_groups: Vec::new(),
        own_currency: etb(),
    };
    let limits = pricing::LimitRules::check(set, &allowed, packs.clone(), calendar).unwrap();
    let one = Rules {
        fees: Arc::new(fees),
        packs: Arc::new(packs),
        limits: Arc::new(limits),
        rates: pricing::ReferenceRates::default(),
        approve_plus_from: None,
        quote_lifetime_ms: 120_000,
        duplicate_window_ms: 600_000,
        submit_wait_ms: 20_000,
        approvals: Vec::new(),
        barred: movement::Barred::default(),
    };
    [one.clone(), one]
}

impl Outside {
    fn guard(&self) -> Work<'_, (), Refused> {
        let down = self.guard_down.load(Ordering::SeqCst);
        Box::pin(async move {
            if down {
                return Err(GeneralError::FeatureDisabled.into());
            }
            Ok(())
        })
    }
}

impl MandateGuard for Outside {
    fn register<'a>(&'a self, _: MandateId, _: &'a Confirmation) -> Work<'a, (), Refused> {
        self.guard()
    }

    fn register_company<'a>(
        &'a self,
        mandate: MandateId,
        approvers: &'a [movement::MovementEvidence],
    ) -> Work<'a, (), Refused> {
        if !self.guard_down.load(Ordering::SeqCst) {
            let entered = (mandate, approvers.len());
            self.entered.lock().unwrap().push(entered);
        }
        self.guard()
    }

    fn end(&self, mandate: MandateId) -> Work<'_, (), Refused> {
        if !self.guard_down.load(Ordering::SeqCst) {
            self.guard_ended.lock().unwrap().push(mandate);
        }
        self.guard()
    }
}

impl PinCheck for Outside {
    fn check<'a>(&'a self, sealed: SealedPin<'a>) -> Work<'a, (), Refused> {
        Box::pin(crate::pins::check(self, sealed))
    }
}

/// No stop order is in force in these tests.
impl wallets::Stops for Silent {
    fn holds<'t>(
        &'t self,
        _: &'t mut kit_db::Tx<'_>,
        _: &'t wallets::About,
    ) -> kit_db::Work<'t, Option<bool>, kit_db::DbError> {
        Box::pin(async { Ok(Some(false)) })
    }
}

impl Outside {
    pub(crate) fn discount(&self, parts: u32) {
        self.discount_ppm.store(parts, Ordering::SeqCst);
    }
}

/// What a user has signed, as `identity` would say it.
#[derive(Clone)]
pub(crate) struct Signature {
    pub(crate) party: PartyId,
    pub(crate) content: String,
    pub(crate) approved: kit_contract::Approved,
    pub(crate) thumb: kit_contract::Hash,
}

impl movement::Confirmers for Outside {
    fn check<'a>(
        &'a self,
        evidence: &'a movement::MovementEvidence,
        content: &'a str,
        _: &'static str,
    ) -> Work<'a, movement::Confirmer, Refused> {
        let key = evidence.key.as_ref().unwrap().as_str().to_owned();
        let found = self.signed.lock().unwrap().get(&key).cloned();
        let found = found.filter(|signed| signed.content == content);
        Box::pin(async move {
            let signed = found.ok_or(Refused::from(kit_errors::GeneralError::NotAllowed))?;
            Ok(movement::Confirmer {
                party: signed.party,
                approved: signed.approved,
                key: signed.thumb,
            })
        })
    }
}

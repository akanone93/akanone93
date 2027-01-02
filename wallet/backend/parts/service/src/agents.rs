// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `agents` and what it asks of `parties`, `wallets`, `risk` and `movement`.

use core::future::Future;
use std::sync::Arc;

use agents::{
    AgentModule, Answer, Application, Balance, Counter, Course, Credit, Customer, CustomerBy, Look,
    Notice, Outside, PayOut, PayOutcome, Purpose, Quote, QuoteAsk, Relation, Service, Supervision,
    Unanswered, Values,
};
use kit_contract::Beside;
use kit_contract::shared::queue::QueueKind;
use kit_contract::shared::{closure, wallet_use};
use kit_contract::{Module, PersonalText, Principal, Token};
use kit_db::Database;
use kit_ids::{
    ApplicationId, Clock as _, Instant, MovementId, OutletId, PartyId, Random, StaffId,
    SystemClock, WalletId, mask_name,
};
use kit_money::Money;
use kit_program::ask::NotDone;
use kit_program::config::ConfigFault;
use kit_program::ground::PerCall;
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use serde_json::json;

use crate::agent_notices;
use crate::around::Around;
use crate::net::{At, Net, Opening, QuoteBody, step};
use rulings::{self, AgentClasses};
use standing::absent;
use standing::{Chosen, House};

/// Everything around `agents`.
struct Peers {
    net: Arc<Net>,
    house: House,
    values: Values,
}

/// The outlet as `movement` is told of it.
fn at(counter: &Counter) -> At<'_> {
    At {
        agent: counter.agent,
        outlet: counter.outlet,
        number: &counter.number,
        name: &counter.name,
    }
}

/// The smallest coin of the currency. Without it cash could not be counted.
fn cash_step(chosen: &Chosen, house: &House) -> Result<i64, StartFault> {
    let key = "money.cashStep";
    let steps = chosen.law_table(key);
    let step = steps
        .as_ref()
        .and_then(|all| all.get(house.currency.code()));
    let step = step.and_then(serde_json::Value::as_str);
    let step = step
        .and_then(|step| step.parse().ok())
        .filter(|step| *step > 0);
    Ok(step.ok_or(ConfigFault::Invalid(key, "a step for the currency"))?)
}

fn values(chosen: &Chosen, house: &House, own: AgentClasses) -> Result<Values, StartFault> {
    let seconds = |key| Ok::<i64, StartFault>(chosen.seconds(key)?.into());
    let count = |key| chosen.count(key);
    let minor = |key, at| chosen.minor_at(key, at, house.currency.decimals());
    // Without a value every payer shows an identity and every difference is told.
    let least = |key| minor(key, 0).unwrap_or(0);
    let class = "agent.cashClassThresholds";
    let classes = minor(class, 0)
        .zip(minor(class, 1))
        .filter(|(low, high)| low < high);
    Ok(Values {
        // Without the document of the classes nobody can be taken on as an agent.
        classes: own.classes,
        contract_version: own.contract_version,
        one_institution: chosen.law_flag("agents.exclusive").unwrap_or(true),
        narrowings: own.narrowings,
        float_loans: false,
        float_low_minimum: least("agent.floatLowMinimum"),
        difference_alert: least("agent.differenceAlert"),
        payer_id_threshold: least("agent.payerIdThreshold"),
        cash_out_id_threshold: least("agent.cashOutIdThreshold"),
        cash_class_thresholds: classes.unwrap_or((0, i64::MAX)),
        cash_step_minor: cash_step(chosen, house)?,
        pass_mark: count("agent.passMark")?,
        test_attempts: count("agent.testAttempts")?,
        test_wait_seconds: seconds("agent.testWait")?,
        training_validity_seconds: seconds("agent.trainingValidity")?,
        training_reminder_seconds: seconds("agent.trainingReminder")?,
        activation_deadline_seconds: seconds("agent.activationDeadline")?,
        class_notice_seconds: seconds("agent.classNotice")?,
        max_distance_metres: count("agent.maxDistance")?,
        max_location_age_seconds: seconds("agent.maxLocationAge")?,
        max_accuracy_metres: count("agent.maxAccuracy")?,
        ussd_cash_services: chosen.word("agent.ussdCashServices")? == "on",
        pause_max_seconds: seconds("agent.pauseMax")?,
        float_history_days: count("agent.floatHistoryDays")?,
        float_low_tenths: chosen.tenths("agent.floatLowDays")?,
        float_rearm_percent: count("agent.floatRearm")?,
        currency: house.currency.code().to_owned(),
        shift_max_seconds: seconds("agent.shiftMax")?,
        utc_offset_seconds: 0,
        lookups_per_hour: count("agent.lookupsPerHour")?,
        self_dealing_limit: count("agent.selfDealingLimit")?.into(),
        handover_timeout_seconds: seconds("agent.handoverTimeout")?,
        handover_answer_seconds: seconds("agent.handoverAnswerLimit")?,
        rebalance_radius_metres: chosen.metres("agent.rebalanceRadius")?,
        rebalance_lifetime_seconds: seconds("agent.rebalanceLifetime")?,
        rebalance_open_max: count("agent.rebalanceOpenMax")?,
        finder_max: count("agent.finderMax")?,
        closed_reports: count("agent.closedReports")?,
        visit_interval_seconds: seconds("agent.visitInterval")?,
        // Until the document names thresholds, the first sign counts.
        supervision: own.supervision.unwrap_or(Supervision {
            inactive_days: 30,
            failed_code_percent: 1,
            failed_code_minimum: 1,
            complaints: 0,
            distance_refusals: 0,
            outside_hours: 0,
            round_trips: 0,
        }),
        ussd_history: count("agent.ussdHistory")?,
    })
}

fn down(_: NotDone) -> Unanswered {
    Unanswered
}

/// The word of a relation and the rights that it gives.
const fn relation(relation: Relation) -> (&'static str, &'static [&'static str]) {
    match relation {
        Relation::OperatesOutlet => ("OPERATES_OUTLET", &["view", "operate", "manage"]),
        Relation::AssistantOf => ("ASSISTANT_OF", &["view", "operate"]),
        Relation::SuperAgentOf => ("SUPER_AGENT_OF", &["view"]),
    }
}

/// The reason of a stop that this module sets.
const STOPPED: &str = "agent_stopped";

impl Peers {
    async fn customer_of(&self, party: &str) -> Answer<Option<Customer>> {
        let found = self.net.masked(party).await.map_err(down)?;
        let currency = self.house.currency.code();
        let filter = json!({"partyId": party, "currency": currency,
            "kind": "WALLET_KIND_CUSTOMER"});
        let wallets = self.net.wallets(filter).await.map_err(down)?;
        let of = || {
            let found = found.filter(|party| party.active() && !party.organisation)?;
            let wallet = wallets.iter().find(|wallet| wallet.main)?;
            if !(wallet.takes && wallet.gives) {
                return None;
            }
            Some(Customer {
                party: PartyId::parse(&found.id).ok()?,
                wallet: WalletId::parse(&wallet.id).ok()?,
                masked: mask_name(&found.name?).ok()?,
            })
        };
        Ok(of())
    }

    async fn fraud(&self, name: &str, party: PartyId, others: &[PartyId]) -> Answer<()> {
        let parties: Vec<_> = others.iter().map(ToString::to_string).collect();
        let party = party.to_string();
        let case = self.net.fraud_case(name, &party, &parties, "agent_conduct");
        case.await.map_err(down)
    }
}

impl Outside for Peers {
    async fn values(&self) -> Answer<Values> {
        let offset = self.house.offset_seconds(SystemClock.now());
        let values = Values {
            utc_offset_seconds: offset.map_err(|_| Unanswered)?,
            ..self.values.clone()
        };
        core::future::ready(Ok(values)).await
    }

    /// The counterparty of an agent is the party itself (settlement.md 15.1).
    async fn end_payout_account(
        &self,
        pass: &Principal,
        destination: &str,
    ) -> Answer<Option<Instant>> {
        let owner = pass.party().ok_or(Unanswered)?.to_string();
        let ended = self.net.end_payout(&owner, destination).await;
        Ok(ended.map_err(down)?.then(|| SystemClock.now()))
    }

    absent! { Err(Unanswered) =>
        serves_elsewhere(PartyId) -> Answer<bool>;
        registered_number(PartyId, &str) -> Answer<bool>;
        course(&str) -> Answer<Option<Course>>;
        grade(&str, &[(String, String)]) -> Answer<Option<u32>>;
        verified_account(PartyId, &str) -> Answer<bool>;
        owes(PartyId) -> Answer<bool>;
        pay_commission(&str, PartyId, Money) -> Answer<Option<MovementId>>;
        statement(PartyId, &str) -> Answer<String>;
        keep_payer(&PersonalText, &str, &PersonalText) -> Answer<String>;
        shares_number(PartyId, &[PartyId]) -> Answer<bool>;
        credit_commission(ApplicationId, PartyId, OutletId) -> Answer<Option<Credit>>;
        use_payer_code(&str, PartyId, &Token) -> Answer<bool>;
        send_balance(&str, PartyId, OutletId) -> Answer<bool>;
        pay_out(&PayOut) -> Answer<PayOutcome>;
    }

    /// Cash and float at an outlet. A payer code is not taken until the engine can check one,
    /// and float does not go to an account outside.
    async fn quote(&self, ask: QuoteAsk) -> Answer<Option<Quote>> {
        let movement_type = match ask.service {
            Service::CashIn => "cash_in",
            Service::CashOut => "cash_out",
            Service::Float => "float_transfer",
        };
        let Some(to) = ask.to.filter(|_| ask.payer_code.is_none()) else {
            return Err(Unanswered);
        };
        // The module asks once for each key of its own, and keeps the answer with it.
        let key = self.net.fresh().ok_or(Unanswered)?;
        let (from, to) = (ask.from.to_string(), to.to_string());
        let currency = self.house.currency;
        let amount = Money::new(currency, ask.amount_minor);
        let body = QuoteBody {
            movement_type,
            source: ("wallet", &from),
            destination: ("wallet", &to),
            amount,
            reference: None,
            mandate: None,
            order: None,
            parent: None,
            own: false,
            service_step: false,
            counter: Some(at(&ask.here)),
            counter_receiver: ask.there.as_ref().map(at),
        };
        let found = match self.net.quote(&key, &body).await {
            Ok(found) => found,
            Err(NotDone::Refused(_)) => return Ok(None),
            Err(NotDone::NotSent | NotDone::Unknown(_)) => return Err(Unanswered),
        };
        let read = || {
            let (fee_minor, tax_minor) = found.charges(currency)?;
            Some(Quote {
                id: found.id()?,
                fee_minor,
                tax_minor,
                // No plan of commission can be released yet.
                commission_minor: 0,
                commission_tax_minor: 0,
            })
        };
        read().map(Some).ok_or(Unanswered)
    }

    async fn own_record(&self, staff: StaffId, party: PartyId) -> Answer<bool> {
        let party = party.to_string();
        self.net.own_record(staff, &party).await.map_err(down)
    }

    async fn application(&self, id: ApplicationId) -> Answer<Option<Application>> {
        let found = self.net.applied(&id.to_string()).await.map_err(down)?;
        Ok(found.and_then(|found| {
            Some(Application {
                party: found.party?,
                open_agent_application: found.counts(),
            })
        }))
    }

    /// A new screening for each asking: a name may have come on a list since.
    async fn screened_clear(&self, party: PartyId) -> Answer<bool> {
        let key = self.net.fresh().ok_or(Unanswered)?;
        let clear = self.net.screened(&key, &party.to_string()).await;
        clear.map_err(down)
    }

    async fn has_right(&self, actor: PartyId, on: &str, right: &str) -> Answer<bool> {
        let actor = actor.to_string();
        self.net.right(&actor, on, right).await.map_err(down)
    }

    async fn relate(&self, kind: Relation, from: &str, to: &str) -> Answer<()> {
        let (kind, rights) = relation(kind);
        let held = self.net.hold(kind, (from, to), rights).await;
        held.map(|_| ()).map_err(down)
    }

    async fn unrelate(&self, kind: Relation, from: &str, to: &str) -> Answer<()> {
        let (kind, _) = relation(kind);
        self.net.let_go(kind, (from, to)).await.map_err(down)
    }

    async fn open_wallet(
        &self,
        owner: &str,
        purpose: Purpose,
        signers: &[String],
    ) -> Answer<WalletId> {
        let word = match purpose {
            Purpose::Float => "FLOAT",
            Purpose::Deposit => "DEPOSIT",
        };
        let opening = Opening {
            kind: "AGENT_FLOAT",
            purpose: word,
            currency: self.house.currency.code(),
            owner,
            party: owner.starts_with("pty_").then_some(owner),
            owner_kind: "agent",
            level: "none",
            evidence: signers,
        };
        let key = step(&["open_wallet", word, owner]).map_err(down)?;
        let made = self.net.open_wallet(&key, &opening).await.map_err(down)?;
        WalletId::parse(&made.id).map_err(|_| Unanswered)
    }

    async fn review(&self, look: &Look) -> Answer<()> {
        let kind = QueueKind::AgentReview;
        let item = crate::net::review(kind, &look.about, look.reason, &look.finding);
        let put = self.net.asking().queue_put(item.ok_or(Unanswered)?);
        put.await.map_err(down)
    }

    async fn restrict(&self, wallet: WalletId, purpose: Purpose, on: bool) -> Answer<()> {
        let side = match purpose {
            Purpose::Float => "BOTH",
            Purpose::Deposit => "OUTGOING",
        };
        let wallet = wallet.to_string();
        let done = self.net.stopped(&wallet, side, STOPPED, on).await;
        done.map_err(down)
    }

    async fn balance(&self, wallet: WalletId) -> Answer<Balance> {
        let found = self.net.position(&wallet.to_string()).await.map_err(down)?;
        Ok(Balance {
            available_minor: found.available.minor_units(),
            as_of: found.as_of,
            stale: false,
        })
    }

    async fn customer(&self, by: CustomerBy<'_>) -> Answer<Option<Customer>> {
        match by {
            CustomerBy::Party(party) => self.customer_of(&party.to_string()).await,
            CustomerBy::Phone(phone) => {
                let found = self.net.by_phone(phone, "payee_confirmation").await;
                match found.map_err(down)?.as_slice() {
                    [one] => self.customer_of(one).await,
                    _ => Ok(None),
                }
            }
            // Only the owner of a receive code can read it, and it is not served.
            CustomerBy::ReceiveCode(_) => Err(Unanswered),
        }
    }

    async fn related(&self, one: PartyId, other: PartyId) -> Answer<bool> {
        let (one, other) = (one.to_string(), other.to_string());
        self.net.related(&one, &other).await.map_err(down)
    }

    async fn report_self_dealing(&self, actor: PartyId, customer: PartyId) -> Answer<()> {
        self.fraud("self_dealing", actor, &[customer]).await
    }

    async fn notify(&self, party: PartyId, notice: Notice) -> Answer<()> {
        let found = agent_notices::message(&self.house, &notice);
        let (template, once, values) = found.ok_or(Unanswered)?;
        let key = step(&["notice", template, &party.to_string(), &once]).map_err(down)?;
        let told = self.net.tell(template, party, &key, values);
        told.await.map_err(down)
    }

    async fn open_case(&self, reference: &str, agent: PartyId) -> Answer<()> {
        self.fraud(reference, agent, &[]).await
    }

    async fn close_wallet(&self, wallet: WalletId) -> Answer<bool> {
        let wallet = wallet.to_string();
        let closed = self.net.end_wallet(&wallet, "agent_ended");
        closed.await.map_err(down)
    }
}

/// How much one step of a job takes on.
const PAGE: u32 = 100;

pub(crate) async fn serve(
    mut common: Common,
    database: Database,
    around: Around,
    _: &ModuleKeys,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    common.delivers::<agents::AgentEvent>(&database, &around.alerts)?;
    let jobs = common.jobs(Module::Agents, &database, &around.alerts, &random);
    common
        .check(agents::Storage, &database, random.as_ref(), agents::QUERIES)
        .await?;
    let register = include_str!("../../../../registers/settings/agents.json");
    let random_of = random.clone();
    let module = around.live_released(register, move |around, chosen, release| {
        let house = House::of(&around.own, release)?;
        let peers = Peers {
            values: values(chosen, &house, rulings::agent_classes(release.all())?)?,
            net: around.net.clone(),
            house,
        };
        let module = AgentModule::new(peers, Arc::new(SystemClock), random_of.clone());
        Ok(module)
    })?;
    let module = Arc::new(module);
    let inbox = crate::news::to_agents(module.clone());
    common.receives(Module::Agents, &database, inbox);
    let work = kit_program::jobs!(jobs, module;
        tend => |ctx| done(Box::pin(module.now().tend(&mut ctx, PAGE)).await);
    );
    let offer = Offer {
        database,
        module: agents::Storage,
        service: "wallet.v1.AgentService",
        operations: agents::OPERATIONS,
        door: move |host: PerCall<agents::Storage>| {
            let held = module.now();
            let shared = Beside(
                closure::DbDoor(held.clone(), host.clone()),
                wallet_use::DbDoor(held.clone(), host.clone()),
            );
            Beside(agents::DbDoor(held, host), shared)
        },
    };
    let shared = &[closure::OPERATIONS, wallet_use::OPERATIONS];
    Box::pin(common.serve_sharing(offer, shared, random, work)).await
}

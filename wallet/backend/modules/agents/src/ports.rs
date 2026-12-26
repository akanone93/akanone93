// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module reaches outside its own database. Every question is asked before a
//! transaction, never inside one, and an answer that does not come is never a yes.

use core::future::Future;

use kit_contract::Principal;
use kit_ids::{ApplicationId, Instant, OutletId, PartyId, StaffId, WalletId};

use crate::{AgentPayoutRhythm, Kind};

/// No answer came.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unanswered;

/// The answer of another module.
pub type Answer<T> = Result<T, Unanswered>;

/// The settings and classes that the configuration holds.
#[derive(Clone, Debug)]
pub struct Values {
    /// The classes of agents.
    pub classes: Vec<Class>,
    /// `agent.oneInstitution`.
    pub one_institution: bool,
    /// The version of the contract that is offered now.
    pub contract_version: String,
    /// `agent.passMark`, in percent.
    pub pass_mark: u32,
    /// `agent.testAttempts`.
    pub test_attempts: u32,
    /// `agent.testWait`, in seconds.
    pub test_wait_seconds: i64,
    /// `agent.trainingValidity`, in seconds.
    pub training_validity_seconds: i64,
    /// `agent.activationDeadline`, in seconds.
    pub activation_deadline_seconds: i64,
    /// `agent.maxDistance`, in metres.
    pub max_distance_metres: u32,
    /// `agent.maxLocationAge`, in seconds.
    pub max_location_age_seconds: i64,
    /// `agent.maxAccuracy`, in metres.
    pub max_accuracy_metres: u32,
    /// `agent.ussdCashServices`.
    pub ussd_cash_services: bool,
    /// `agent.pauseMax`, in seconds.
    pub pause_max_seconds: i64,
    /// `agent.floatHistoryDays`.
    pub float_history_days: u32,
    /// `agent.floatLowDays`, in tenths of a day.
    pub float_low_tenths: u32,
    /// `agent.floatLowMinimum`, in minor units.
    pub float_low_minimum: i64,
    /// `agent.floatRearm`, in percent.
    pub float_rearm_percent: u32,
    /// The currency of the float.
    pub currency: String,
    /// `agent.trainingReminder`, in seconds.
    pub training_reminder_seconds: i64,
    /// `agent.classNotice`, in seconds.
    pub class_notice_seconds: i64,
    /// The dated changes by which a class loses services. `classes` names what the class
    /// offered before them.
    pub narrowings: Vec<Narrowing>,
    /// Whether the institution offers float loans.
    pub float_loans: bool,
    /// `agent.differenceAlert`, in minor units.
    pub difference_alert: i64,
    /// `agent.shiftMax`, in seconds.
    pub shift_max_seconds: i64,
    /// What the local time of the country is ahead of UTC.
    pub utc_offset_seconds: i64,
    /// `money.cashStep` of the currency, in minor units.
    pub cash_step_minor: i64,
    /// `agent.payerIdThreshold`, in minor units.
    pub payer_id_threshold: i64,
    /// `agent.cashOutIdThreshold`, in minor units.
    pub cash_out_id_threshold: i64,
    /// `agent.lookupsPerHour`.
    pub lookups_per_hour: u32,
    /// `agent.selfDealingLimit`, in minor units.
    pub self_dealing_limit: i64,
    /// `agent.handoverTimeout`, in seconds.
    pub handover_timeout_seconds: i64,
    /// `agent.handoverAnswerLimit`, in seconds.
    pub handover_answer_seconds: i64,
    /// `agent.rebalanceRadius`, in metres.
    pub rebalance_radius_metres: u32,
    /// `agent.rebalanceLifetime`, in seconds.
    pub rebalance_lifetime_seconds: i64,
    /// `agent.rebalanceOpenMax`.
    pub rebalance_open_max: u32,
    /// `agent.cashClassThresholds`, in minor units: below the first the finder says `no`,
    /// below the second `limited`.
    pub cash_class_thresholds: (i64, i64),
    /// `agent.finderMax`.
    pub finder_max: u32,
    /// `agent.closedReports`.
    pub closed_reports: u32,
    /// `agent.visitInterval`, in seconds.
    pub visit_interval_seconds: i64,
    /// `agent.supervisionThresholds`.
    pub supervision: Supervision,
    /// `agent.ussdHistory`.
    pub ussd_history: u32,
}

/// `agent.supervisionThresholds`, each over the last 30 days; above it a case is opened.
#[derive(Clone, Copy, Debug)]
pub struct Supervision {
    /// Days without a completed service.
    pub inactive_days: u32,
    /// Share of failed payer codes, in percent.
    pub failed_code_percent: u32,
    /// The fewest codes from which a share says something.
    pub failed_code_minimum: u32,
    /// Complaints.
    pub complaints: u32,
    /// Refusals for the distance.
    pub distance_refusals: u32,
    /// Services outside the hours of the outlet.
    pub outside_hours: u32,
    /// Float that went out and came back within a day.
    pub round_trips: u32,
}

/// A payment to the payout account at the end of a contract (AGT-115).
#[derive(Clone, Debug)]
pub struct PayOut {
    /// The same on every repeat; the same key gives the same movement.
    pub key: String,
    /// The agent.
    pub agent: PartyId,
    /// The float or deposit that is paid.
    pub wallet: WalletId,
    /// The verified payout account.
    pub account: String,
    /// The amount.
    pub amount: kit_money::Money,
    /// The two persons of the staff who approved.
    pub approved_by: [StaffId; 2],
}

/// How `movement` answered a [`PayOut`].
#[derive(Clone, Copy, Debug)]
pub enum PayOutcome {
    /// The money is at the account.
    Paid(kit_ids::MovementId),
    /// The payment failed; the money is where it was.
    Failed,
    /// Not decided yet.
    Pending,
}

impl Values {
    /// Whether every value lies within the bounds of the document. Values outside are not used.
    #[must_use]
    pub fn within_bounds(&self) -> bool {
        (50..=100).contains(&self.pass_mark)
            && (1..=10).contains(&self.test_attempts)
            && (0..=604_800).contains(&self.test_wait_seconds)
            && (7_776_000..=63_072_000).contains(&self.training_validity_seconds)
            && (604_800..=15_552_000).contains(&self.activation_deadline_seconds)
            && (10..=500).contains(&self.max_distance_metres)
            && (30..=900).contains(&self.max_location_age_seconds)
            && (10..=500).contains(&self.max_accuracy_metres)
            && (900..=86_400).contains(&self.pause_max_seconds)
            && (7..=60).contains(&self.float_history_days)
            && (1..=50).contains(&self.float_low_tenths)
            && self.float_low_minimum >= 0
            && (5..=100).contains(&self.float_rearm_percent)
            && (604_800..=7_776_000).contains(&self.training_reminder_seconds)
            && (0..=5_184_000).contains(&self.class_notice_seconds)
            && self.difference_alert >= 0
            && (28_800..=86_400).contains(&self.shift_max_seconds)
            && (-50_400..=50_400).contains(&self.utc_offset_seconds)
            && self.cash_step_minor > 0
            && self.payer_id_threshold >= 0
            && self.cash_out_id_threshold >= 0
            && (10..=600).contains(&self.lookups_per_hour)
            && self.self_dealing_limit >= 0
            && (120..=3600).contains(&self.handover_timeout_seconds)
            && (3600..=259_200).contains(&self.handover_answer_seconds)
            && (500..=50_000).contains(&self.rebalance_radius_metres)
            && (1800..=172_800).contains(&self.rebalance_lifetime_seconds)
            && (1..=10).contains(&self.rebalance_open_max)
            && self.cash_class_thresholds.0 >= 0
            && self.cash_class_thresholds.0 < self.cash_class_thresholds.1
            && (10..=100).contains(&self.finder_max)
            && (2..=20).contains(&self.closed_reports)
            && (2_592_000..=63_072_000).contains(&self.visit_interval_seconds)
            && self.supervision.inactive_days > 0
            && (3..=10).contains(&self.ussd_history)
            && (1..=100).contains(&self.supervision.failed_code_percent)
            && self.supervision.failed_code_minimum > 0
    }
}

/// One class of agents.
#[derive(Clone, Debug)]
pub struct Class {
    /// The code.
    pub code: String,
    /// The services of the class.
    pub services: Vec<Kind>,
    /// The checks of the suitability record.
    pub checks: Vec<String>,
    /// The security deposit in minor units, where one is required.
    pub deposit_minor: Option<i64>,
    /// The area of a mobile class as corners in ten millionths of a degree, latitude first.
    pub area: Option<Vec<(i64, i64)>>,
    /// The rhythm of the commission payout.
    pub payout: AgentPayoutRhythm,
    /// The most outlets.
    pub max_outlets: u32,
    /// The most assistants.
    pub max_assistants: u32,
}

/// A dated change of a class that takes services away (AGT-013).
#[derive(Clone, Debug)]
pub struct Narrowing {
    /// The class.
    pub class_code: String,
    /// The services that end.
    pub services: Vec<Kind>,
    /// The date of the change.
    pub from: Instant,
}

/// What an agent is told ahead of time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// A deposit went through at the outlet (AGT-122, MSG-034).
    ServiceDone {
        /// The number of the outlet.
        outlet_number: String,
        /// The reference.
        reference: String,
    },
    /// A rebalancing request that was accepted has ended (AGT-041).
    RebalanceEnded {
        /// The request.
        request: String,
    },
    /// Cash was confirmed by one side only (AGT-043).
    RebalanceAsked {
        /// The request.
        request: String,
    },
    /// A cash-out was paid; the outlet shows it with a sound (AGT-060).
    CashOutPaid {
        /// The amount in minor units.
        amount_minor: i64,
        /// The reference.
        reference: String,
    },
    /// Whether the cash was handed over (AGT-066).
    HandoverAsked {
        /// The reference.
        reference: String,
    },
    /// The customer reports that no cash was received (AGT-065).
    HandoverDisputed {
        /// The reference.
        reference: String,
    },
    /// The staff decided about a hand-over (AGT-067).
    HandoverDecided {
        /// The reference.
        reference: String,
    },
    /// Cash was paid into the wallet of the customer (AGT-055).
    CashDeposited {
        /// The amount in minor units.
        amount_minor: i64,
        /// The fee in minor units.
        fee_minor: i64,
        /// The currency.
        currency: String,
        /// The number of the outlet.
        outlet_number: String,
        /// The public name of the outlet.
        outlet_name: String,
        /// The reference.
        reference: String,
    },
    /// The counted cash of a shift differs by more than the setting (AGT-092).
    CashDifference {
        /// The shift.
        shift: String,
    },
    /// A card was handed out at an outlet (AGT-083, AGT-105).
    CardHandedOut {
        /// The number of the outlet.
        outlet_number: String,
        /// The reference.
        reference: String,
    },
    /// Cash was taken out of the wallet of the customer (AGT-105).
    CashWithdrawn {
        /// The amount in minor units.
        amount_minor: i64,
        /// The currency.
        currency: String,
        /// The number of the outlet.
        outlet_number: String,
        /// The public name of the outlet.
        outlet_name: String,
        /// The reference.
        reference: String,
    },
    /// A service did not go through: state and reference (AGT-105, AGT-122).
    ServiceFailed {
        /// The number of the outlet.
        outlet_number: String,
        /// The reference.
        reference: String,
    },
    /// A shift was ended without a count (AGT-092).
    ShiftNotCounted {
        /// The shift.
        shift: String,
    },
    /// The training must be passed again by then (AGT-006).
    TrainingDue {
        /// The due date.
        due: Instant,
    },
    /// The class offers less from then on (AGT-013).
    ClassNarrows {
        /// The date of the change.
        from: Instant,
    },
}

/// An application of `onboarding`.
#[derive(Clone, Copy, Debug)]
pub struct Application {
    /// The applicant.
    pub party: PartyId,
    /// Whether it is of the kind `agent` and still counts.
    pub open_agent_application: bool,
}

/// The course in one language.
#[derive(Clone, Debug)]
pub struct Course {
    /// The version.
    pub version: String,
    /// The languages of the institution.
    pub languages: Vec<String>,
    /// The questions.
    pub questions: Vec<String>,
}

/// The balance of a wallet.
#[derive(Clone, Copy, Debug)]
pub struct Balance {
    /// What is available, in minor units.
    pub available_minor: i64,
    /// The time the value holds.
    pub as_of: Instant,
    /// Whether it may be out of date.
    pub stale: bool,
}

/// The wallet that the module asks `wallets` to open, once for an owner and a purpose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// The float of an outlet.
    Float,
    /// The security deposit of an agent.
    Deposit,
}

/// A relation of `parties`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    /// `operates_outlet`.
    OperatesOutlet,
    /// `assistant_of`.
    AssistantOf,
    /// `super_agent_of`.
    SuperAgentOf,
}

/// A movement of float that `movement` is asked to quote.
#[derive(Clone, Debug)]
pub struct QuoteAsk {
    /// What the movement is for.
    pub service: Service,
    /// The agent of the outlet, for the limits and the commission of pricing (AGT-071).
    pub agent: PartyId,
    /// The outlet.
    pub outlet: OutletId,
    /// The customer of a cash service.
    pub customer: Option<PartyId>,
    /// The customer's payer code, which `movement` checks and uses once (AGT-061).
    pub payer_code: Option<kit_contract::Token>,
    /// The float that is debited.
    pub from: WalletId,
    /// The float that is credited, or nothing for a withdrawal.
    pub to: Option<WalletId>,
    /// The verified payout account of a withdrawal.
    pub account: Option<String>,
    /// The amount in minor units.
    pub amount_minor: i64,
    /// The person who acts.
    pub actor: PartyId,
    /// The channel of the request, whose limits `movement` applies (AGT-025).
    pub channel: kit_contract::Channel,
}

/// The `commission_credit` that `movement` booked for a registration (AGT-080).
#[derive(Clone, Copy, Debug)]
pub struct Credit {
    /// The movement.
    pub movement: kit_ids::MovementId,
    /// The commission before tax, in minor units.
    pub gross_minor: i64,
    /// The tax withheld.
    pub tax_minor: i64,
}

/// A quote of `movement`.
#[derive(Clone, Debug)]
pub struct Quote {
    /// The ID of the quote.
    pub id: String,
    /// The fee in minor units.
    pub fee_minor: i64,
    /// The tax in minor units.
    pub tax_minor: i64,
    /// The commission of the outlet's side, before tax.
    pub commission_minor: i64,
    /// The tax withheld from the commission.
    pub commission_tax_minor: i64,
}

/// What a quote is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    /// Float to float or to the payout account.
    Float,
    /// `cash_in`.
    CashIn,
    /// `cash_out`.
    CashOut,
}

/// How an actor names a customer.
#[derive(Clone, Copy)]
pub enum CustomerBy<'a> {
    /// The phone number.
    Phone(&'a str),
    /// The scanned receive code.
    ReceiveCode(&'a str),
    /// The signed-in customer.
    Party(PartyId),
}

/// A customer with a wallet that can be used now.
#[derive(Clone, Debug)]
pub struct Customer {
    /// The party.
    pub party: PartyId,
    /// The wallet.
    pub wallet: WalletId,
    /// The name as it is shown to the actor.
    pub masked: kit_ids::Masked,
}

/// The other modules. The program connects them; tests have their own.
pub trait Outside: Send + Sync {
    /// The settings and classes.
    fn values(&self) -> impl Future<Output = Answer<Values>> + Send;
    /// An application of `onboarding`, or nothing.
    fn application(
        &self,
        id: ApplicationId,
    ) -> impl Future<Output = Answer<Option<Application>>> + Send;
    /// Whether the party is found to serve another institution.
    fn serves_elsewhere(&self, party: PartyId) -> impl Future<Output = Answer<bool>> + Send;
    /// Whether the person of the staff is, or is related to, this party.
    fn own_record(
        &self,
        staff: StaffId,
        party: PartyId,
    ) -> impl Future<Output = Answer<bool>> + Send;
    /// `risk.Screen`: whether there is no open hit.
    fn screened_clear(&self, party: PartyId) -> impl Future<Output = Answer<bool>> + Send;
    /// `party.CheckRight`: whether the person has the right for this outlet or agent.
    fn has_right(
        &self,
        actor: PartyId,
        on: &str,
        right: &str,
    ) -> impl Future<Output = Answer<bool>> + Send;
    /// `party.AddRelation`; the same again changes nothing.
    fn relate(
        &self,
        relation: Relation,
        from: &str,
        to: &str,
    ) -> impl Future<Output = Answer<()>> + Send;
    /// `party.EndRelation`; the same again changes nothing.
    fn unrelate(
        &self,
        relation: Relation,
        from: &str,
        to: &str,
    ) -> impl Future<Output = Answer<()>> + Send;
    /// Whether the person sends from this registered number of an outlet, PIN checked.
    fn registered_number(
        &self,
        actor: PartyId,
        reference: &str,
    ) -> impl Future<Output = Answer<bool>> + Send;
    /// `wallet.Open`; the same owner and purpose give the same wallet.
    fn open_wallet(
        &self,
        owner: &str,
        purpose: Purpose,
    ) -> impl Future<Output = Answer<WalletId>> + Send;
    /// `wallet.SetRestriction`: both sides of a float, the debit of a deposit; or lifts it.
    fn restrict(
        &self,
        wallet: WalletId,
        purpose: Purpose,
        on: bool,
    ) -> impl Future<Output = Answer<()>> + Send;
    /// `wallet.GetBalance`.
    fn balance(&self, wallet: WalletId) -> impl Future<Output = Answer<Balance>> + Send;
    /// The course in this language.
    fn course(&self, language: &str) -> impl Future<Output = Answer<Option<Course>>> + Send;
    /// The score of the answers in percent; nothing for a version that is not offered.
    fn grade(
        &self,
        version: &str,
        answers: &[(String, String)],
    ) -> impl Future<Output = Answer<Option<u32>>> + Send;
    /// Whether this is the verified payout account of the party.
    fn verified_account(
        &self,
        party: PartyId,
        account: &str,
    ) -> impl Future<Output = Answer<bool>> + Send;
    /// `settlement.EndPayoutAccount` with the pass of the owner, which `settlement` checks
    /// itself. Gives the time of the end, or nothing where `settlement` refuses.
    fn end_payout_account(
        &self,
        pass: &Principal,
        destination: &str,
    ) -> impl Future<Output = Answer<Option<Instant>>> + Send;
    /// Whether money of this party is still open: a movement, a dispute or an exception of
    /// `settlement`.
    fn owes(&self, party: PartyId) -> impl Future<Output = Answer<bool>> + Send;
    /// A message of `messages`; the same notice again sends nothing.
    fn notify(&self, party: PartyId, notice: Notice) -> impl Future<Output = Answer<()>> + Send;
    /// The customer with a wallet that can receive and pay. Nothing for every other cause,
    /// after the same work, so that the causes cannot be told apart (AGT-051).
    fn customer(&self, by: CustomerBy<'_>)
    -> impl Future<Output = Answer<Option<Customer>>> + Send;
    /// Whether the two parties are declared relatives.
    fn related(&self, one: PartyId, other: PartyId) -> impl Future<Output = Answer<bool>> + Send;
    /// `risk.OpenCase` for a deal with an own wallet; the same again opens nothing.
    fn report_self_dealing(
        &self,
        actor: PartyId,
        customer: PartyId,
    ) -> impl Future<Output = Answer<()>> + Send;
    /// The `commission_payout` of `movement` to the float of the agent. The payout ID is the
    /// key: the same again gives the same movement. Nothing where `movement` refuses.
    fn pay_commission(
        &self,
        payout: &str,
        agent: PartyId,
        amount: kit_money::Money,
    ) -> impl Future<Output = Answer<Option<kit_ids::MovementId>>> + Send;
    /// The signed statement, made by the part `worker` and shown through
    /// `message.GetDocument`; gives the document ID.
    fn statement(
        &self,
        agent: PartyId,
        period: &str,
        lines: &str,
    ) -> impl Future<Output = Answer<String>> + Send;
    /// An item of the queue `agent_review`; the same subject again adds nothing.
    fn review(&self, subject: &str) -> impl Future<Output = Answer<()>> + Send;
    /// `party.PutExternalAccount` of a payer; gives the reference.
    fn keep_payer(
        &self,
        name: &kit_contract::PersonalText,
        document_type: &str,
        document_number: &kit_contract::PersonalText,
    ) -> impl Future<Output = Answer<String>> + Send;
    /// Whether a phone number of the customer is a number of one of these persons.
    fn shares_number(
        &self,
        customer: PartyId,
        persons: &[PartyId],
    ) -> impl Future<Output = Answer<bool>> + Send;
    /// `movement`: one `commission_credit` for the application. The application is the key: the
    /// same again gives the same movement. Nothing where `movement` refuses.
    fn credit_commission(
        &self,
        application: ApplicationId,
        agent: PartyId,
        outlet: kit_ids::OutletId,
    ) -> impl Future<Output = Answer<Option<Credit>>> + Send;
    /// `identity`: whether this is the payer code of the customer for this act; it uses the code
    /// once. The same reference with the same customer and code gives the same answer.
    fn use_payer_code(
        &self,
        reference: &str,
        customer: PartyId,
        code: &kit_contract::Token,
    ) -> impl Future<Output = Answer<bool>> + Send;
    /// `messages`: the balance of the customer's wallet as a slip at the outlet or an SMS to the
    /// customer. This module never learns the figure (AGT-084). The same reference sends once.
    fn send_balance(
        &self,
        reference: &str,
        customer: PartyId,
        outlet: kit_ids::OutletId,
    ) -> impl Future<Output = Answer<bool>> + Send;
    /// `risk.OpenCase` about an agent; the same reference again opens nothing (AGT-110).
    fn open_case(&self, reference: &str, agent: PartyId)
    -> impl Future<Output = Answer<()>> + Send;
    /// `movement`: a withdrawal to the payout account with the approval of two persons.
    fn pay_out(&self, order: &PayOut) -> impl Future<Output = Answer<PayOutcome>> + Send;
    /// `wallet.Close`; whether the wallet is closed now. The same again changes nothing.
    fn close_wallet(&self, wallet: WalletId) -> impl Future<Output = Answer<bool>> + Send;
    /// `movement.Quote`, or nothing where `movement` refuses.
    fn quote(&self, ask: QuoteAsk) -> impl Future<Output = Answer<Option<Quote>>> + Send;
}

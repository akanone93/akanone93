// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a module of this program asks of other modules, in the words of the interface: the
//! program holds no crate of a module that it asks (`ARC-001`). Every answer is read field by
//! field; a field that is missing or unknown makes no answer.

mod connector;
mod facts;
mod message;
mod movement;
mod outlet;
mod party;
mod protection;
mod rates;
mod registration;
mod settlement;
mod wallet;

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use aws_lc_rs::hmac;
use kit_contract::shared::queue::{QueueItem, QueueKind, QueuePriority};
use kit_contract::{Code, EntityRef, Halted, Module, Refused, UuidText, Value};
use kit_errors::{GeneralError, RecordId, ToRead, UnknownCode, Unresolved};
use kit_ids::{PartyId, Random, SystemClock};
use kit_program::ask::{Asking, Called, NotDone, intention};
use kit_program::config::{ConfigFault, Settings};
use kit_program::part::{Common, hex};
use kit_program::relay::Relay;
use kit_program::run::StartFault;
use kit_request::passes_to;

pub(crate) use connector::{Class, Kind, Outward, Said};
pub(crate) use facts::{Applied, Facts};
pub(crate) use message::Filled;
pub(crate) use movement::{
    At, End, Look, MandateBody, QuoteBody, Quoted, Standing, referred, referring,
};
pub(crate) use outlet::ServeBody;
pub(crate) use party::{Alike, Masked, Outside, Text};
pub(crate) use settlement::Days;
pub(crate) use wallet::{Held, Line, Opening, Wallet};

/// The longest time of a reading and of a change.
const READING: Duration = Duration::from_secs(3);
const CHANGE: Duration = Duration::from_secs(10);
/// When a caller tries again after a part that did not answer.
const AGAIN: Duration = Duration::from_secs(5);

/// `INSUFFICIENT_FUNDS`, as the engine refuses a payment without cover.
pub(crate) const NO_MONEY: u16 = 1003;
/// `STOPPED_FOR_SAFETY`, as a stop order refuses a movement.
pub(crate) const STOPPED: u16 = 18;

/// Declares the operations that this program asks, and the list that a test compares with
/// their owners.
macro_rules! called {
    ($($name:ident = $full:literal, $of:ident, $acts:literal;)+) => {
        $(pub(crate) const $name: Called = Called { name: $full, of: Module::$of, acts: $acts };)+
        #[cfg(test)]
        const ALL: &[Called] = &[$($name),+];
    };
}

called! {
    QUOTE = "movement.Quote", Movement, true;
    SUBMIT = "movement.Submit", Movement, true;
    GET_STATE = "movement.GetState", Movement, false;
    GET_MANDATE = "movement.GetMandate", Movement, false;
    GET_FOR_MERCHANT = "movement.GetForMerchant", Movement, false;
    REPORT_RESULT = "movement.ReportResult", Movement, true;
    GET_FOR_CASE = "movement.GetForCase", Movement, false;
    PUT_MANDATE = "movement.PutMandate", Movement, true;
    END_MANDATE = "movement.EndMandate", Movement, true;
    APPROVE_ONLINE = "movement.ApproveOnlineCard", Movement, true;
    OPEN_WALLET = "wallet.Open", Wallets, true;
    CLOSE_WALLET = "wallet.Close", Wallets, true;
    GET_WALLET = "wallet.Get", Wallets, false;
    LIST_WALLETS = "wallet.List", Wallets, false;
    GET_BALANCE = "wallet.GetBalance", Wallets, false;
    LIST_ENTRIES = "wallet.ListEntries", Wallets, false;
    SET_RESTRICTION = "wallet.SetRestriction", Wallets, true;
    LIFT_RESTRICTION = "wallet.LiftRestriction", Wallets, true;
    GET_PARTY = "party.Get", Parties, false;
    GET_MASKED = "party.GetMasked", Parties, false;
    FIND_BY_VALUE = "party.FindByValue", Parties, false;
    CHECK_RIGHT = "party.CheckRight", Parties, false;
    ADD_RELATION = "party.AddRelation", Parties, true;
    END_RELATION = "party.EndRelation", Parties, true;
    LIST_RELATIONS = "party.ListRelations", Parties, false;
    PUT_ACCOUNT = "party.PutExternalAccount", Parties, true;
    GET_ACCOUNT = "party.GetExternalAccount", Parties, false;
    CREATE_PARTY = "party.Create", Parties, true;
    SET_LEVEL = "party.SetLevel", Parties, true;
    SET_STATUS = "party.SetStatus", Parties, true;
    PUT_NOTE = "party.PutNote", Parties, true;
    GET_NOTE = "party.GetNote", Parties, false;
    GET_CARE = "party.GetCare", Parties, false;
    CALL_DIRECT = "connector.CallDirect", Connectors, true;
    CHECK_CONSENT = "consent.Check", Consent, false;
    CHECK_HOLD = "consent.CheckHold", Consent, false;
    COMPARE_NAME = "party.CompareName", Parties, false;
    GIVE_CONSENT = "consent.Give", Consent, true;
    CONFIRM_CLOSED = "consent.ConfirmClosed", Consent, true;
    SUBMIT_PART = "consent.SubmitPart", Consent, true;
    OPEN_CASE = "risk.OpenCase", Risk, true;
    SCREEN = "risk.Screen", Risk, true;
    GET_RATING = "risk.GetPartyRating", Risk, false;
    CHECK_STAFF = "risk.CheckStaffLink", Risk, false;
    RESOLVE_CODE = "merchant.ResolveCode", Merchants, false;
    LIST_BATCHES = "settlement.ListBatches", Settlement, false;
    GET_BATCH = "settlement.GetBatch", Settlement, false;
    END_PAYOUT_ACCOUNT = "settlement.EndPayoutAccount", Settlement, true;
    SEND = "message.Send", Messages, true;
    SERVE_FROM_FLOAT = "agent.ServeFromFloat", Agents, true;
    GET_RATES = "pricing.GetRates", PricingLimits, false;
    SET_PROTECTION = "risk.SetProtection", Risk, true;
    END_SESSION = "identity.EndSession", Identity, true;
    BLOCK_ACCESS = "identity.BlockAccess", Identity, true;
    GET_STANDING = "onboarding.GetStanding", Onboarding, false;
    REQUEST_RECALL = "transfer.RequestRecall", Transfers, true;
    OPEN_DISPUTE = "support.OpenDispute", Support, true;
    GET_BY_REFERENCE = "movement.GetByReference", Movement, false;
    GET_CHANGE = "staff.GetChange", Staff, false;
    PREPARE_CHANGE = "staff.PrepareChange", Staff, true;
    WITHDRAW_CHANGE = "staff.WithdrawChange", Staff, true;
    OBJECT_CHANGE = "staff.ObjectChange", Staff, true;
}

/// The modules that a program can be told to reach, with the name of their service.
const REACHED: &[(Module, &str, &str)] = &[
    (
        Module::Movement,
        "movement.address",
        "wallet.v1.MovementService",
    ),
    (
        Module::Wallets,
        "wallets.address",
        "wallet.v1.WalletService",
    ),
    (Module::Parties, "parties.address", "wallet.v1.PartyService"),
    (
        Module::Connectors,
        "connectors.address",
        "wallet.v1.ConnectorService",
    ),
    (
        Module::Consent,
        "consent.address",
        "wallet.v1.ConsentService",
    ),
    (
        Module::Messages,
        "messages.address",
        "wallet.v1.MessageService",
    ),
    (Module::Risk, "risk.address", "wallet.v1.RiskService"),
    (
        Module::Identity,
        "identity.address",
        "wallet.v1.IdentityService",
    ),
    (
        Module::Merchants,
        "merchants.address",
        "wallet.v1.MerchantService",
    ),
    (
        Module::Onboarding,
        "onboarding.address",
        "wallet.v1.OnboardingService",
    ),
    (
        Module::Transfers,
        "transfers.address",
        "wallet.v1.TransferService",
    ),
    (
        Module::Settlement,
        "settlement.address",
        "wallet.v1.SettlementService",
    ),
    (
        Module::PricingLimits,
        "pricing.address",
        "wallet.v1.PricingService",
    ),
    (
        Module::Operations,
        "operations.address",
        "wallet.v1.OpsService",
    ),
    (
        Module::Payments,
        "payments.address",
        "wallet.v1.PaymentService",
    ),
    (Module::Cards, "cards.address", "wallet.v1.CardService"),
    (
        Module::Lending,
        "lending.address",
        "wallet.v1.LendingService",
    ),
    (
        Module::Savings,
        "savings.address",
        "wallet.v1.SavingsService",
    ),
    (Module::Agents, "agents.address", "wallet.v1.AgentService"),
    (
        Module::Business,
        "business.address",
        "wallet.v1.BusinessService",
    ),
    (
        Module::Marketplace,
        "marketplace.address",
        "wallet.v1.MarketService",
    ),
    (
        Module::Support,
        "support.address",
        "wallet.v1.SupportService",
    ),
    (Module::Reach, "reach.address", "wallet.v1.ReachService"),
    (Module::Trust, "trust.address", "wallet.v1.TrustService"),
    (Module::Staff, "staff.address", "wallet.v1.StaffService"),
    (
        Module::Configuration,
        "configuration.address",
        "wallet.v1.ConfigService",
    ),
    (Module::Ledger, "ledger.address", "wallet.v1.LedgerService"),
    (Module::Guard, "guard.address", "wallet.v1.GuardService"),
    (
        Module::Reporting,
        "reporting.address",
        "wallet.v1.ReportService",
    ),
    (
        Module::Migration,
        "migration.address",
        "wallet.v1.MigrationService",
    ),
    (
        Module::Accounts,
        "accounts.address",
        "wallet.v1.AccountService",
    ),
];

/// The modules whose addresses every program knows.
const COMMON: [Module; 3] = [Module::Identity, Module::Staff, Module::Configuration];

/// The settings of this file, for the list of known settings.
pub(crate) fn known() -> impl Iterator<Item = &'static str> {
    REACHED
        .iter()
        .map(|(_, key, _)| *key)
        .chain(connector::TYPES.iter().map(|(_, key)| *key))
}

/// What the configuration says about the other side: addresses and connectors.
#[derive(Default)]
pub(crate) struct Reach {
    addresses: BTreeMap<Module, SocketAddr>,
    connectors: BTreeMap<connector::Kind, String>,
}

impl Reach {
    /// Reads the addresses that `module` may call; one that it may not call is a fault.
    pub(crate) fn read(settings: &Settings, module: Module) -> Result<Self, ConfigFault> {
        let mut reach = Self::default();
        for (of, key, _) in REACHED {
            if settings.text(key).is_ok() {
                let may = kit_request::may_call(module, *of)
                    || kit_request::shares_any(module, *of)
                    || passes_to(module, *of);
                // Every program knows these addresses for the lists of ended sessions and of staff
                // and for the releases; only who may call the module asks it more.
                if !may && COMMON.contains(of) {
                    continue;
                }
                if !may {
                    return Err(ConfigFault::Invalid(
                        key,
                        "no address: the module never calls it",
                    ));
                }
                reach.addresses.insert(*of, settings.address(key)?);
            }
        }
        for (kind, key) in connector::TYPES {
            if let Ok(id) = settings.text(key) {
                reach.connectors.insert(*kind, id.to_owned());
            }
        }
        Ok(reach)
    }

    /// The ports that the program connects to.
    pub(crate) fn ports(&self) -> impl Iterator<Item = u16> {
        self.addresses.values().map(SocketAddr::port)
    }
}

/// What the module of this program hands on for persons, with the modules behind it whose
/// address the file names; nothing for a module that hands nothing on.
pub(crate) fn relay(
    common: &Common,
    module: Module,
    reach: &Reach,
) -> Result<Option<Relay>, StartFault> {
    let behind = |service: &&kit_declared::Service| passes_to(module, service.module);
    let behind: Vec<_> = kit_declared::SERVICES.iter().filter(behind).collect();
    let (mut asking, mut reached) = (
        Asking::new(module, common.home, common.source()?, Arc::new(SystemClock)),
        Vec::new(),
    );
    for service in behind {
        if let Some(address) = reach.addresses.get(&service.module) {
            asking = asking.reaching(service.module, *address, service.name);
            reached.push(service);
        }
    }
    if reached.is_empty() {
        return Ok(None);
    }
    let relay = Relay::new(module, asking);
    let all = reached.into_iter().fold(relay, |relay, service| {
        relay.with(service.module, service.name, service.operations)
    });
    Ok(Some(all))
}

/// The connections of the module of this program.
pub(crate) struct Net {
    asking: Asking,
    connectors: BTreeMap<connector::Kind, String>,
    content: Option<hmac::Key>,
    random: Arc<dyn Random>,
}

impl Net {
    pub(crate) fn new(
        common: &Common,
        module: Module,
        reach: Reach,
        random: Arc<dyn Random>,
    ) -> Result<Arc<Self>, StartFault> {
        let time = Arc::new(SystemClock);
        let mut asking = Asking::new(module, common.home, common.source()?, time);
        for (of, _, service) in REACHED {
            if let Some(address) = reach.addresses.get(of) {
                asking = asking.reaching(*of, *address, service);
            }
        }
        let content = if reach.connectors.is_empty() {
            None
        } else {
            let text = std::fs::read_to_string(common.keys.join("connector-content"));
            let text = text.map_err(|_| StartFault::Keys("the key of a content"))?;
            let key = hex(text.trim_end()).filter(|key| key.len() == 32);
            let key = key.ok_or(StartFault::Keys("the key of a content"))?;
            Some(hmac::Key::new(hmac::HMAC_SHA256, &key))
        };
        Ok(Arc::new(Self {
            asking,
            connectors: reach.connectors,
            content,
            random,
        }))
    }

    pub(crate) async fn read(&self, called: Called, body: Value) -> Result<Value, NotDone> {
        Box::pin(self.asking.call(called, None, &body, READING)).await
    }

    pub(crate) async fn act(
        &self,
        called: Called,
        key: &UuidText,
        body: Value,
    ) -> Result<Value, NotDone> {
        Box::pin(self.asking.call(called, Some(key), &body, CHANGE)).await
    }

    /// The connections, for the interfaces that many modules have.
    pub(crate) const fn asking(&self) -> &Asking {
        &self.asking
    }

    /// A key that nobody has used.
    pub(crate) fn fresh(&self) -> Option<UuidText> {
        let mut once = [0; 16];
        self.random.fill(&mut once);
        kit_program::ask::key_of(once)
    }
}

/// The key of a step of this module: the same step gives the same key.
pub(crate) fn step(parts: &[&str]) -> Result<UuidText, NotDone> {
    intention(parts).ok_or(NotDone::NotSent)
}

/// The key that a module has made for its step.
pub(crate) fn keyed(key: [u8; 16]) -> Result<UuidText, NotDone> {
    kit_program::ask::key_of(key).ok_or(NotDone::NotSent)
}

/// An identifier with this prefix that these parts alone decide, for a record that this module
/// makes at another one: a repeat names the same record.
pub(crate) fn minted(prefix: &str, parts: &[&str]) -> Result<String, NotDone> {
    let mut whole = vec![prefix];
    whole.extend_from_slice(parts);
    let seed = step(&whole)?;
    let digits = seed.as_str().replace('-', "");
    let mut bytes = [0_u8; 16];
    let read = hex(&digits).filter(|read| read.len() == bytes.len());
    bytes.copy_from_slice(&read.ok_or(NotDone::NotSent)?);
    // The bits that name the version 7, the form of every identifier.
    bytes[6] = bytes[6] & 0x0f | 0x70;
    let body = kit_ids::MandateId::from_bytes(bytes).map_err(|_| NotDone::NotSent)?;
    let body = body.to_string();
    let (_, body) = body.split_once('_').ok_or(NotDone::NotSent)?;
    Ok(format!("{prefix}_{body}"))
}

/// An item of a queue of staff about `subject`. `what` is the name of this one reason: the same
/// name is the same item, and a later reason about the same subject is another one.
pub(crate) fn review(
    kind: QueueKind,
    subject: &str,
    reason: &str,
    what: &str,
) -> Option<QueueItem> {
    let named = intention(&[kind.code(), subject, what])?;
    let id = format!("{}:{subject}:{}", kind.code(), named.as_str());
    Some(QueueItem {
        id: Code::parse(&id).ok()?,
        kind,
        subject_id: EntityRef::parse(subject).ok()?,
        party_id: PartyId::parse(subject).ok(),
        priority: QueuePriority::Normal,
        deadline_at: None,
        reason_code: Code::parse(reason).ok()?,
    })
}

/// A text of an answer.
pub(crate) fn text(value: &Value, name: &str) -> Option<String> {
    value.get(name)?.as_str().map(str::to_owned)
}

/// What came is no answer: nobody knows more than before.
pub(crate) const fn unread() -> NotDone {
    NotDone::Unknown(None)
}

/// The end of an operation that has changed nothing here, for the caller of the module.
pub(crate) fn halted(fault: NotDone) -> Halted {
    match fault {
        NotDone::Refused(failure) => Halted::Refused(Refused::from(failure)),
        NotDone::Unknown(Some(unresolved)) => Halted::Unknown(unresolved),
        NotDone::NotSent | NotDone::Unknown(None) => {
            Halted::from(GeneralError::DependencyUnavailable { after: AGAIN })
        }
    }
}

/// The end of an operation that may have changed something: `record` says where to read it.
pub(crate) fn unsettled(fault: NotDone, record: &str) -> Halted {
    let to_read = RecordId::parse(record).map(ToRead::from);
    match (fault, to_read) {
        (NotDone::Unknown(None), Some(record)) => {
            Halted::Unknown(Unresolved::new(UnknownCode::DEADLINE_EXCEEDED, record))
        }
        (fault, _) => halted(fault),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use kit_contract::{Effect, Operation};

    use super::*;

    // Verifies: ARC-004.
    #[test]
    fn every_question_is_an_operation_of_its_owner() {
        // Those that only modules may call stand in no list of operations for persons.
        let own: &[&[Operation]] = &[
            ::movement::OPERATIONS,
            wallets::OPERATIONS,
            parties::OPERATIONS,
            connectors::OPERATIONS,
            consent::OPERATIONS,
            risk::OPERATIONS,
            merchants::OPERATIONS,
            ::messages::OPERATIONS,
            ::settlement::OPERATIONS,
            identity::OPERATIONS,
            onboarding::OPERATIONS,
            transfers::OPERATIONS,
            operations::OPERATIONS,
            staff::OPERATIONS,
        ];
        let named = kit_declared::SERVICES.iter().map(|one| one.operations);
        let owners: Vec<&[Operation]> = own.iter().copied().chain(named).collect();
        for called in ALL {
            let mut all = owners.iter().flat_map(|own| own.iter());
            let found = all.find(|o| o.full_name == called.name).unwrap();
            assert_eq!(
                found.effect != Effect::Reads,
                called.acts,
                "{}",
                called.name
            );
            let service = REACHED.iter().find(|(of, ..)| *of == called.of).unwrap().2;
            assert!(service.starts_with("wallet.v1."), "{service}");
        }
    }
}

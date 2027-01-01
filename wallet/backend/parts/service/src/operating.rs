// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `operations`. It asks `risk` as itself about an action of a member of staff, and
//! every other module with the pass of that person (`staffwork`). Where no module answers a
//! question yet, the port says that it is down, and nothing is opened or decided without it.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};
use aws_lc_rs::{digest, hmac};
use kit_contract::Beside;
use kit_contract::Module;
use kit_contract::shared::queue;
use kit_contract::shared::queue::QueueKind;
use kit_contract::{Code, EntityRef, PersonalText, Principal, Token};
use kit_db::Database;
use kit_ids::{
    BusinessDate, Clock as _, MovementId, PartyId, PrivateTextId, Random, StaffChangeId, StaffId,
    SystemClock,
};
use kit_money::Currency;
use kit_program::alerts::Alerts;
use kit_program::config::ConfigFault;
use kit_program::ground::PerCall;
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use kit_program::staffed::StaffRights;
use operations::{
    Account, ActFault, ActionCall, AdjustmentLine, Alarms, Books, Criterion, Daily, DecisionCall,
    Down, Files, Help, HelpFact, OpsEntry, OpsMatch, OpsModule, OpsSection, PeerFault, Peers,
    Record, Root, Sheet, StaffAct, StaffOutcome, System, SystemValue, Visibility, Watch,
};
use rulings::Checklist;
use standing::{Chosen, House, Live, Release, Standing};

use crate::around::Around;
use crate::net::Net;
use crate::staffwork;

const REGISTER: &str = include_str!("../../../../registers/settings/operations.json");

/// The limits and times of the module in force (operations.md §12).
#[derive(Debug, PartialEq, Eq)]
struct Limits {
    view_seconds: u32,
    visibility: Visibility,
    results: u32,
    searches: u32,
    idle_seconds: u32,
    amber_percent: u32,
    escalate_seconds: u32,
    amount_tries: u32,
    export_rows: u32,
    export_seconds: u32,
    bulk_rows: u32,
}

impl Limits {
    fn read(chosen: &Chosen) -> Result<Self, ConfigFault> {
        Ok(Self {
            view_seconds: chosen.seconds("ops.customerViewLifetime")?,
            visibility: match chosen.word("ops.customerViewVisibility")? {
                "none" => Visibility::None,
                "actions_only" => Visibility::ActionsOnly,
                "all" => Visibility::All,
                _ => {
                    let form = "`all`, `actions_only` or `none`";
                    return Err(ConfigFault::Invalid("ops.customerViewVisibility", form));
                }
            },
            results: chosen.count("ops.searchMaxResults")?,
            searches: chosen.count("ops.searchDailyMax")?,
            idle_seconds: chosen.seconds("ops.claimIdleTimeout")?,
            amber_percent: chosen.count("ops.deadlineAmber")?,
            escalate_seconds: chosen.seconds("ops.escalateBefore")?,
            amount_tries: chosen.count("ops.amountTries")?,
            export_rows: chosen.count("ops.exportMaxRows")?,
            export_seconds: chosen.seconds("ops.exportFileLifetime")?,
            bulk_rows: chosen.count("ops.bulkMaxRows")?,
        })
    }
}

/// The delivered `ops.queueDeadlines` (operations.md §18) in days; a business day counts as a
/// calendar day. An item whose deadline another module sets is due at once without one.
const fn usual_days(kind: QueueKind) -> u32 {
    match kind {
        QueueKind::IdentityReview
        | QueueKind::WalletReview
        | QueueKind::ScreeningHits
        | QueueKind::UnknownMovements => 1,
        QueueKind::LoanReview => 2,
        QueueKind::MerchantReview | QueueKind::MigrationExceptions => 3,
        QueueKind::AmlAlerts | QueueKind::Hardship | QueueKind::AgentReview => 5,
        QueueKind::PartnerReview => 10,
        _ => 0,
    }
}

/// The kinds of `ops.queueDeadlines` whose time is set here, in seconds.
fn deadlines(chosen: &Chosen) -> Result<Vec<(QueueKind, u32)>, ConfigFault> {
    let key = "ops.queueDeadlines";
    let kinds = QueueKind::ALL.iter().filter_map(|kind| {
        let usual = match kind {
            QueueKind::RecoveryReview => 4 * 3_600,
            _ => usual_days(*kind).saturating_mul(86_400),
        };
        (usual > 0).then_some((*kind, usual))
    });
    let set = kinds.map(|(kind, usual)| {
        let time = chosen.span_named(key, kind.code(), Duration::from_secs(usual.into()))?;
        let time = u32::try_from(time.as_secs());
        Ok((kind, time.map_err(|_| ConfigFault::Invalid(key, "a span"))?))
    });
    set.collect()
}

fn adjustment_limit(chosen: &Chosen, home: Currency) -> Option<i64> {
    let limit = chosen.minor_at("ops.adjustmentLimit", 0, home.decimals());
    limit.filter(|limit| *limit >= 0)
}

/// The permitted pairs of debit and credit (operations.md §16), before both directions are
/// written out.
const PAIRS: [(&[&str], &[&str], bool); 9] = [
    (&["5400"], &["2000", "2100", "2200", "2300"], false),
    (&["2000", "2100", "2200", "2300"], &["5400"], false),
    (&["1900", "2900"], &["2000", "2100", "2200"], true),
    (&["1200"], &["2000"], true),
    (&["1000"], &["1200"], true),
    (&["2000", "2100", "2200"], &["1320"], false),
    (&["5400"], &["1320"], false),
    (&["2600"], &["2000"], true),
    (&["1000"], &["3000"], true),
];

/// `ops.adjustmentPairs`: `§16` for all of them, or some of them as `5400/2000`. A pair that
/// does not stand in §16 is refused.
fn adjustment_pairs(chosen: &Chosen) -> Result<Vec<(String, String)>, ConfigFault> {
    let key = "ops.adjustmentPairs";
    let all: BTreeSet<(&str, &str)> = PAIRS
        .iter()
        .flat_map(|(debits, credits, both)| {
            let pairs = debits
                .iter()
                .flat_map(move |debit| credits.iter().map(move |credit| (*debit, *credit)));
            pairs.flat_map(move |(debit, credit)| {
                [Some((debit, credit)), both.then_some((credit, debit))]
            })
        })
        .flatten()
        .collect();
    let said = chosen.words(key);
    let own = |(debit, credit): (&str, &str)| (debit.to_owned(), credit.to_owned());
    if said == ["§16"] {
        return Ok(all.into_iter().map(own).collect());
    }
    let some = said.iter().map(|pair| {
        let pair = pair.split_once('/')?;
        all.contains(&pair).then(|| own(pair))
    });
    let some: Option<Vec<_>> = some.collect();
    some.ok_or(ConfigFault::Invalid(key, "pairs of operations.md §16"))
}

/// The checklists of the document `staff_queues`, where a role without a time of its own has
/// that of `ops.checklistDue`.
fn checklists(chosen: &Chosen, all: Vec<Checklist>) -> Result<Vec<(Checklist, u32)>, ConfigFault> {
    let key = "ops.checklistDue";
    let minutes = chosen.minutes(key)?;
    let usual = match minutes.as_slice() {
        [one] => *one,
        _ => return Err(ConfigFault::Invalid(key, "one time of the day")),
    };
    let timed = all.into_iter().map(|one| {
        let due = one.due.unwrap_or(usual);
        (one, due)
    });
    Ok(timed.collect())
}

/// What the release in force says to this module.
struct Told {
    limits: Limits,
    deadlines: Vec<(QueueKind, u32)>,
    /// `ops.adjustmentLimit` in minor units; nothing asks for the third signature.
    adjustment_limit: Option<i64>,
    pairs: Vec<(String, String)>,
    /// The checklist of each role with the minute of the day at which it must be signed.
    checklists: Vec<(Checklist, u32)>,
    /// Nothing in a test cell without a release.
    house: Option<House>,
}

struct Absent {
    alerts: Alerts,
    mark: hmac::Key,
    seal: RandomizedNonceKey,
    started: BusinessDate,
    told: Live<Told>,
    /// Nothing in a test cell without a release.
    standing: Option<Arc<Standing>>,
    net: Arc<Net>,
    staff: Arc<StaffRights>,
}

fn down<T>() -> Result<T, Down> {
    Err(Down)
}

fn peer<T>() -> Result<T, PeerFault> {
    Err(PeerFault::Down)
}

pub(crate) fn sha(bytes: &[u8]) -> [u8; 32] {
    let mut out = [0; 32];
    out.copy_from_slice(digest::digest(&digest::SHA256, bytes).as_ref());
    out
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "a refusing port awaits nothing"
)]
impl Files for Absent {
    async fn rows(&self, _: &Principal, _: &Code, _: &[Code], _: bool) -> Result<Sheet, PeerFault> {
        peer()
    }
    async fn change_class(&self, _: &Principal, _: &str) -> Result<i16, Down> {
        down()
    }
    async fn bulk_file(&self, _: &Principal, _: &str) -> Result<Vec<u8>, PeerFault> {
        peer()
    }
    async fn presence(
        &self,
        _: &Principal,
        _: PartyId,
        _: &'static str,
        _: &Token,
    ) -> Result<bool, PeerFault> {
        peer()
    }
    fn needs_presence(&self, _: &Principal, _: &str) -> bool {
        true
    }
    fn export_max_rows(&self) -> u32 {
        self.told.now().limits.export_rows
    }
    fn export_lifetime_seconds(&self) -> u32 {
        self.told.now().limits.export_seconds
    }
    fn bulk_max_rows(&self) -> u32 {
        self.told.now().limits.bulk_rows
    }
    fn persons_step(&self) -> u32 {
        0
    }
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "a refusing port awaits nothing"
)]
impl Daily for Absent {
    fn checklist(&self, role: &Code) -> Vec<Code> {
        let told = self.told.now();
        let own = told.checklists.iter().find(|(one, _)| one.role == *role);
        own.map_or_else(Vec::new, |(one, _)| one.points.clone())
    }
    fn due_checklists(&self) -> Vec<(Code, BusinessDate)> {
        let told = self.told.now();
        let Some(house) = &told.house else {
            return Vec::new();
        };
        let (day, minute) = house.now(SystemClock.now());
        let today = self.today();
        if !house.business(day) {
            return Vec::new();
        }
        let late = told
            .checklists
            .iter()
            .filter(|(_, due)| *due <= u32::from(minute));
        late.map(|(one, _)| (one.role.clone(), today)).collect()
    }
    fn today(&self) -> BusinessDate {
        // The day of the institution, not that of the world (`CFG-003`).
        let now = SystemClock.now();
        let told = self.told.now();
        let now = match &told.house {
            Some(house) => house.now(now).0.to_string(),
            None => now.to_string(),
        };
        let day = now.get(..10).and_then(|day| BusinessDate::parse(day).ok());
        day.unwrap_or(self.started)
    }
    async fn note_has_customer_data(&self, _: &Principal, _: PrivateTextId) -> Result<bool, Down> {
        down()
    }
    // A sealed row is the nonce and the content with its tag; a failure stores nothing
    // that opens.
    fn seal(&self, row: &[u8], plain: &[u8]) -> Vec<u8> {
        let mut sealed = plain.to_vec();
        match self
            .seal
            .seal_in_place_append_tag(Aad::from(row), &mut sealed)
        {
            Ok(nonce) => [nonce.as_ref().as_slice(), &sealed].concat(),
            Err(_) => Vec::new(),
        }
    }
    fn open(&self, row: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
        let (nonce, content) = sealed.split_at_checked(NONCE_LEN)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
        let mut content = content.to_vec();
        let plain = self
            .seal
            .open_in_place(nonce, Aad::from(row), &mut content)
            .ok()?;
        Some(plain.to_vec())
    }
    fn is_live(&self) -> bool {
        true
    }
    async fn probe(&self, _: &str) -> Result<(), Down> {
        down()
    }
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "a refusing port awaits nothing"
)]
impl Help for Absent {
    async fn facts(&self, _: &Principal) -> Result<Vec<HelpFact>, Down> {
        down()
    }
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "a refusing port awaits nothing"
)]
impl System for Absent {
    async fn area(&self, _: &Principal, _: &'static str) -> Result<Vec<SystemValue>, Down> {
        down()
    }
    async fn repeat_job(&self, _: &Principal, _: &EntityRef, _: &str) -> Result<(), ActFault> {
        Err(ActFault::Lost)
    }
    async fn stop_job(&self, _: &Principal, _: &EntityRef, _: &str) -> Result<(), ActFault> {
        Err(ActFault::Lost)
    }
    fn is_test(&self) -> bool {
        false
    }
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "a refusing port awaits nothing"
)]
impl Books for Absent {
    async fn accounts(
        &self,
        _: &Principal,
        _: Currency,
        _: &[AdjustmentLine],
    ) -> Result<Vec<Account>, PeerFault> {
        peer()
    }
    async fn better_correction(
        &self,
        _: &Principal,
        _: &str,
        _: &[EntityRef],
    ) -> Result<Option<Code>, Down> {
        down()
    }
    async fn proof_difference(&self, _: &Principal, _: &[EntityRef]) -> Result<bool, Down> {
        down()
    }
    async fn case_exists(&self, _: &Principal, _: &str) -> Result<bool, Down> {
        down()
    }
    async fn open_adjustment(
        &self,
        _: &Principal,
        _: &[u8],
        _: i16,
        _: &str,
    ) -> Result<StaffChangeId, PeerFault> {
        peer()
    }
    async fn post(
        &self,
        _: &Principal,
        _: &[u8],
        _: &str,
        _: &str,
    ) -> Result<MovementId, ActFault> {
        Err(ActFault::Lost)
    }
    fn digest(&self, bytes: &[u8]) -> [u8; 32] {
        sha(bytes)
    }
    fn adjustment_limit(&self, currency: Currency) -> Option<i64> {
        // The setting is an amount of the home currency; in another one it is not known.
        let told = self.told.now();
        let home = told.house.as_ref()?.currency;
        told.adjustment_limit.filter(|_| home == currency)
    }
    fn money_step(&self, _: Currency) -> Option<i64> {
        None
    }
    fn adjustment_pairs(&self) -> Vec<(String, String)> {
        self.told.now().pairs.clone()
    }
    fn amount_tries(&self) -> u32 {
        self.told.now().limits.amount_tries
    }
    fn change_life_seconds(&self) -> u32 {
        0
    }
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "a refusing port awaits nothing"
)]
impl Watch for Absent {
    async fn store(&self, _: &[Record]) -> Result<(), Down> {
        down()
    }
}

impl Alarms for Absent {
    // The subject stays here: an alert names no person and no record.
    fn raise(&self, code: &'static str, _: &str) {
        self.alerts.raise(code);
    }
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "a refusing port awaits nothing"
)]
impl Peers for Absent {
    fn settings_in_force(&self) -> bool {
        self.standing
            .as_ref()
            .is_none_or(|standing| standing.current())
    }
    async fn staff_decision(
        &self,
        principal: &Principal,
        act: StaffAct<'_>,
    ) -> Result<StaffOutcome, Down> {
        crate::asked::decide(self.net.asking(), principal, act).await
    }

    async fn find(&self, _: &Principal, criterion: Criterion<'_>) -> Result<Vec<OpsMatch>, Down> {
        staffwork::find(&self.net, criterion).await
    }
    async fn protected(&self, _: &Principal, parties: &[PartyId]) -> Result<Vec<PartyId>, Down> {
        staffwork::protected(&self.net, parties).await
    }
    async fn unit_of(&self, _: &Principal, person: StaffId) -> Result<Option<Code>, Down> {
        staffwork::unit(&self.staff, person)
    }
    async fn queues_of(&self, pass: &Principal) -> Result<Vec<QueueKind>, Down> {
        let person = pass.staff_id().ok_or(Down)?;
        Ok(staffwork::queues(&self.staff.held_by(person)))
    }
    async fn role_of(
        &self,
        _: &Principal,
        person: StaffId,
        wanted: &[&str],
    ) -> Result<Option<Code>, Down> {
        staffwork::role(&self.staff, person, wanted)
    }
    fn content_mark(&self, content: &[u8]) -> [u8; 32] {
        let mut out = [0; 32];
        out.copy_from_slice(hmac::sign(&self.mark, content).as_ref());
        out
    }
    async fn witnessed(&self, _: &Principal, _: u64, _: u64) -> Result<Vec<Root>, Down> {
        down()
    }
    async fn section(
        &self,
        _: &Principal,
        _: PartyId,
        _: OpsSection,
    ) -> Result<Vec<OpsEntry>, PeerFault> {
        peer()
    }
    async fn reveal(&self, _: &Principal, _: PartyId, _: &Code) -> Result<PersonalText, PeerFault> {
        peer()
    }
    fn view_lifetime_seconds(&self) -> u32 {
        self.told.now().limits.view_seconds
    }
    fn view_visibility(&self) -> Visibility {
        self.told.now().limits.visibility
    }
    fn reveal_hourly_max(&self) -> u32 {
        0
    }
    async fn state_of(
        &self,
        _: &Principal,
        action: &'static str,
        subject: &str,
    ) -> Result<[u8; 32], Down> {
        let state = staffwork::state_of(&self.net, action, subject).await?;
        Ok(self.content_mark(&state))
    }
    async fn prepare_change(
        &self,
        pass: &Principal,
        call: ActionCall<'_>,
    ) -> Result<StaffChangeId, PeerFault> {
        let person = pass.staff_id().ok_or(PeerFault::Denied)?;
        staffwork::prepare(&self.net, person, call).await
    }
    async fn end_change(&self, pass: &Principal, change: &str) -> Result<(), Down> {
        let person = pass.staff_id().ok_or(Down)?;
        staffwork::end(&self.net, person, change).await
    }
    async fn act(&self, _: &Principal, call: ActionCall<'_>) -> Result<(), ActFault> {
        staffwork::act(&self.net, call).await
    }
    async fn queues_for(&self, _: &Principal, person: StaffId) -> Result<Vec<QueueKind>, Down> {
        Ok(staffwork::queues(&self.staff.held_by(person)))
    }
    fn needs_second(&self, _: &str, _: &Code) -> bool {
        true
    }
    async fn decide(&self, _: &Principal, _: DecisionCall<'_>) -> Result<(), ActFault> {
        Err(ActFault::Lost)
    }
    fn escalate_before_seconds(&self) -> u32 {
        self.told.now().limits.escalate_seconds
    }
    fn queue_deadline_seconds(&self, kind: QueueKind) -> u32 {
        let told = self.told.now();
        let set = told.deadlines.iter().find(|(of, _)| *of == kind);
        set.map_or(0, |(_, seconds)| *seconds)
    }
    fn claim_idle_seconds(&self) -> u32 {
        self.told.now().limits.idle_seconds
    }
    fn deadline_amber_percent(&self) -> u32 {
        self.told.now().limits.amber_percent
    }
    fn search_max_results(&self) -> u32 {
        self.told.now().limits.results
    }
    fn search_daily_max(&self) -> u32 {
        self.told.now().limits.searches
    }
    async fn alert(&self, _: StaffId, code: &'static str) {
        self.raise(code, "");
    }
}

pub(crate) async fn serve(
    mut common: Common,
    database: Database,
    keys: &ModuleKeys,
    random: Arc<dyn Random>,
    (around, net): (Option<Around>, Arc<Net>),
) -> Result<(), StartFault> {
    common
        .check(
            operations::Storage,
            &database,
            random.as_ref(),
            operations::QUERIES,
        )
        .await?;
    let now = SystemClock.now().to_string();
    let started = now.get(..10).and_then(|day| BusinessDate::parse(day).ok());
    let (told, standing) = if let Some(around) = around {
        let make = |around: &Around, chosen: &Chosen, release: &Release| {
            let house = House::of(&around.own, release)?;
            let limits = Limits::read(chosen)?;
            Ok(Told {
                limits,
                deadlines: deadlines(chosen)?,
                adjustment_limit: adjustment_limit(chosen, house.currency),
                pairs: adjustment_pairs(chosen)?,
                checklists: checklists(chosen, rulings::checklists(release.all())?)?,
                house: Some(house),
            })
        };
        (around.live_released(REGISTER, make)?, Some(around.standing))
    } else {
        let chosen = Chosen::delivered(REGISTER)?;
        let (limits, deadlines) = (Limits::read(&chosen)?, deadlines(&chosen)?);
        let house = None;
        (
            Live::fixed(Told {
                limits,
                deadlines,
                adjustment_limit: None,
                pairs: adjustment_pairs(&chosen)?,
                checklists: Vec::new(),
                house,
            }),
            None,
        )
    };
    let alerts = common.alerts(Module::Operations, &random)?;
    let peers = Absent {
        alerts: alerts.clone(),
        told,
        standing,
        net,
        staff: common.staff.clone(),
        mark: hmac::Key::new(hmac::HMAC_SHA256, &keys.mark),
        seal: RandomizedNonceKey::new(&AES_256_GCM, &keys.seal)
            .map_err(|_| StartFault::Keys("the keys of the module"))?,
        started: started.ok_or(StartFault::Serve("the clock"))?,
    };
    let module = Arc::new(OpsModule::new(
        Arc::new(peers),
        Arc::new(SystemClock),
        random.clone(),
    ));
    common.delivers::<operations::OpsEvent>(&database, &alerts)?;
    let jobs = common.jobs(Module::Operations, &database, &alerts, &random);
    let work = kit_program::jobs!(jobs, module;
        tick => |ctx| done(module.tick(&mut ctx).await);
        send_probe => |ctx| done(module.send_probe(&mut ctx).await);
    );
    let offer = Offer {
        database,
        module: operations::Storage,
        service: "wallet.v1.OpsService",
        operations: operations::OPERATIONS,
        door: move |host: PerCall<operations::Storage>| {
            let held = module.clone();
            let shared = queue::DbDoor(held.clone(), host.clone());
            Beside(operations::DbDoor(held, host), shared)
        },
    };
    Box::pin(common.serve_sharing(offer, &[queue::OPERATIONS], random, work)).await
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    fn own(key: &str, text: &str) -> Chosen {
        let one = serde_json::json!({"settings": [{"keys": [key], "default": text}]});
        Chosen::delivered(&one.to_string()).unwrap()
    }

    // Verifies: CFG-113.
    #[test]
    fn a_queue_has_the_time_of_the_institution_and_else_the_usual_one() {
        let key = "ops.queueDeadlines";
        let of = |text: &str, kind| {
            let all = deadlines(&own(key, text)).unwrap();
            all.into_iter().find(|(of, _)| *of == kind).map(|(_, s)| s)
        };
        let set = "loan_review 1 bd, recovery_review 2 h";
        assert_eq!(of(set, QueueKind::LoanReview), Some(86_400));
        assert_eq!(of(set, QueueKind::RecoveryReview), Some(7_200));
        assert_eq!(of(set, QueueKind::Hardship), Some(5 * 86_400));
        assert_eq!(of("§18", QueueKind::RecoveryReview), Some(4 * 3_600));
        // The owner of a complaint sets its time, so that it is due at once without one.
        assert_eq!(of(set, QueueKind::Complaints), None);
        for wrong in ["loan_review soon", "loan_review 0 d"] {
            assert!(deadlines(&own(key, wrong)).is_err(), "{wrong}");
        }
    }

    // Verifies: OPS-061, CFG-113.
    // Key: ops.adjustmentPairs.
    #[test]
    fn an_institution_can_only_narrow_the_pairs_of_an_adjustment() {
        let pairs = |text| adjustment_pairs(&own("ops.adjustmentPairs", text));
        let has = |all: &[(String, String)], debit: &str, credit: &str| {
            all.iter()
                .any(|(one, other)| one == debit && other == credit)
        };
        let all = pairs("§16").unwrap();
        // 4 and 4 for compensation, 12, 2, 2, 3, 1, 2 and 2 for the rest.
        assert_eq!(all.len(), 32);
        assert!(has(&all, "2000", "1200") && has(&all, "1200", "2000"));
        assert!(has(&all, "5400", "1320") && !has(&all, "1320", "5400"));
        let some = pairs("5400/2000, 2000/1200").unwrap();
        assert!(some.len() == 2 && has(&some, "2000", "1200"));
        for wrong in ["1320/5400", "5400", "5400/2000, 9999/2000"] {
            assert!(pairs(wrong).is_err(), "{wrong}");
        }
    }

    // Verifies: OPS-090, CFG-113.
    // Key: ops.checklistDue.
    #[test]
    fn a_checklist_without_a_time_of_its_own_has_that_of_the_institution() {
        let list = |role: &str, due| Checklist {
            role: Code::parse(role).unwrap(),
            points: vec![Code::parse("bank_checked").unwrap()],
            due,
        };
        let all = vec![list("treasury", Some(600)), list("support_lead", None)];
        let timed = |text| checklists(&own("ops.checklistDue", text), all.clone());
        let found: Vec<u32> = timed("17:30")
            .unwrap()
            .iter()
            .map(|(_, due)| *due)
            .collect();
        assert_eq!(found, [600, 1_050]);
        assert!(timed("25:00").is_err() && timed("08:00, 12:00").is_err());
    }

    // Verifies: CFG-113.
    #[test]
    fn an_adjustment_without_a_limit_of_the_institution_needs_the_third_signature() {
        let limit = |text| {
            let home = Currency::parse("KWD").unwrap();
            adjustment_limit(&own("ops.adjustmentLimit", text), home)
        };
        assert_eq!(limit("country value"), None);
        assert_eq!(limit("250 in the main unit"), Some(250_000));
        assert_eq!(limit("0"), Some(0));
    }

    // Verifies: CFG-116 (U).
    #[test]
    fn a_changed_value_changes_the_limits_of_staff() {
        let read = |register: &str| Limits::read(&Chosen::delivered(register).unwrap());
        let changed = [
            ("ops.customerViewLifetime", "14 min"),
            ("ops.customerViewVisibility", "`none`"),
            ("ops.searchMaxResults", "19"),
            ("ops.searchDailyMax", "150 per person"),
            ("ops.claimIdleTimeout", "31 min"),
            ("ops.deadlineAmber", "26% of the time to the deadline"),
            ("ops.escalateBefore", "3 h"),
            ("ops.amountTries", "3"),
            ("ops.exportMaxRows", "9,000"),
            ("ops.exportFileLifetime", "23 h"),
            ("ops.bulkMaxRows", "4,000"),
        ];
        let mut register: serde_json::Value = serde_json::from_str(REGISTER).unwrap();
        let rows = register.get_mut("settings").unwrap().as_array_mut();
        for row in rows.unwrap() {
            let to = changed.iter().find(|(key, _)| {
                row.pointer("/keys/0").and_then(serde_json::Value::as_str) == Some(key)
            });
            if let Some((_, to)) = to {
                *row.get_mut("default").unwrap() = (*to).into();
            }
        }
        let expected = Limits {
            view_seconds: 840,
            visibility: Visibility::None,
            results: 19,
            searches: 150,
            idle_seconds: 1_860,
            amber_percent: 26,
            escalate_seconds: 10_800,
            amount_tries: 3,
            export_rows: 9_000,
            export_seconds: 82_800,
            bulk_rows: 4_000,
        };
        assert_eq!(read(&register.to_string()).unwrap(), expected);
        // A word that nobody knows is never "all".
        let unknown = REGISTER.replace("`all`", "`most`");
        assert_ne!(unknown, REGISTER);
        assert!(read(&unknown).is_err());
    }
}

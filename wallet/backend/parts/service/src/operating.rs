// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `operations`. Of the other modules it asks `risk` alone, about an action of a
//! member of staff, and follows the releases of `configuration`; every other port, the watch and
//! the alarms answer that they are down, and whatever needs a second person or a person present
//! still does.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};
use aws_lc_rs::{digest, hmac};
use kit_contract::Module;
use kit_contract::shared::queue::QueueKind;
use kit_contract::{Code, EntityRef, PersonalText, Principal, Token};
use kit_db::Database;
use kit_ids::{
    BusinessDate, Clock as _, MovementId, PartyId, PrivateTextId, Random, StaffChangeId, StaffId,
    SystemClock,
};
use kit_money::Currency;
use kit_program::ask::Asking;
use kit_program::config::ConfigFault;
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use operations::{
    Account, ActFault, ActionCall, AdjustmentLine, Alarms, Books, Criterion, Daily, DecisionCall,
    Down, Files, Help, HelpFact, OpsEntry, OpsMatch, OpsModule, OpsSection, PeerFault, Peers,
    Record, Root, Sheet, StaffAct, StaffOutcome, System, SystemValue, Visibility, Watch,
};
use standing::{Chosen, House, Live, Standing};

use crate::around::Around;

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

/// What the release in force says to this module.
struct Told {
    limits: Limits,
    deadlines: Vec<(QueueKind, u32)>,
    /// `ops.adjustmentLimit` in minor units; nothing asks for the third signature.
    adjustment_limit: Option<i64>,
    /// Nothing in a test cell without a release.
    house: Option<House>,
}

struct Absent {
    mark: hmac::Key,
    seal: RandomizedNonceKey,
    started: BusinessDate,
    told: Live<Told>,
    /// Nothing in a test cell without a release.
    standing: Option<Arc<Standing>>,
    /// `risk`, where the program knows its address.
    asking: Option<Asking>,
}

fn down<T>() -> Result<T, Down> {
    Err(Down)
}

fn peer<T>() -> Result<T, PeerFault> {
    Err(PeerFault::Down)
}

fn sha(bytes: &[u8]) -> [u8; 32] {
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
    fn checklist(&self, _: &Code) -> Vec<Code> {
        Vec::new()
    }
    fn due_checklists(&self) -> Vec<(Code, BusinessDate)> {
        Vec::new()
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
        Vec::new()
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
    // No monitoring is connected: the line goes to the log of the machine, without the subject.
    fn raise(&self, code: &'static str, _: &str) {
        let mut out = std::io::stderr();
        drop(std::io::Write::write_fmt(
            &mut out,
            format_args!("alarm {code}\n"),
        ));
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
        let asking = self.asking.as_ref().ok_or(Down)?;
        crate::asked::decide(asking, principal, act).await
    }

    async fn find(&self, _: &Principal, _: Criterion<'_>) -> Result<Vec<OpsMatch>, Down> {
        down()
    }
    async fn protected(&self, _: &Principal, _: &[PartyId]) -> Result<Vec<PartyId>, Down> {
        down()
    }
    async fn unit_of(&self, _: &Principal, _: StaffId) -> Result<Option<Code>, Down> {
        down()
    }
    async fn queues_of(&self, _: &Principal) -> Result<Vec<QueueKind>, Down> {
        down()
    }
    async fn role_of(&self, _: &Principal, _: StaffId) -> Result<Option<Code>, Down> {
        down()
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
    async fn state_of(&self, _: &Principal, _: &'static str, _: &str) -> Result<[u8; 32], Down> {
        down()
    }
    async fn prepare_change(
        &self,
        _: &Principal,
        _: ActionCall<'_>,
    ) -> Result<StaffChangeId, PeerFault> {
        peer()
    }
    async fn end_change(&self, _: &Principal, _: &str) -> Result<(), Down> {
        down()
    }
    async fn act(&self, _: &Principal, _: ActionCall<'_>) -> Result<(), ActFault> {
        Err(ActFault::Lost)
    }
    async fn queues_for(&self, _: &Principal, _: StaffId) -> Result<Vec<QueueKind>, Down> {
        down()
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
    (around, risk): (Option<Around>, Option<SocketAddr>),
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
    let asking = match risk {
        None => None,
        Some(address) => {
            let time = Arc::new(SystemClock);
            let source = common.source()?;
            let asking = Asking::new(Module::Operations, common.home, source, time);
            Some(asking.reaching(Module::Risk, address, "wallet.v1.RiskService"))
        }
    };
    let (told, standing) = if let Some(around) = around {
        let make = |_: &Around, chosen: &Chosen, house: House| {
            let limits = Limits::read(chosen)?;
            Ok(Told {
                limits,
                deadlines: deadlines(chosen)?,
                adjustment_limit: adjustment_limit(chosen, house.currency),
                house: Some(house),
            })
        };
        (around.live_alone(REGISTER, make)?, Some(around.standing))
    } else {
        let chosen = Chosen::delivered(REGISTER)?;
        let (limits, deadlines) = (Limits::read(&chosen)?, deadlines(&chosen)?);
        let house = None;
        (
            Live::fixed(Told {
                limits,
                deadlines,
                adjustment_limit: None,
                house,
            }),
            None,
        )
    };
    let peers = Absent {
        told,
        standing,
        asking,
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
    let alerts = common.alerts(Module::Operations, &random)?;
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
        door: move |host| operations::DbDoor(module.clone(), host),
    };
    Box::pin(common.serve(offer, random, work)).await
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

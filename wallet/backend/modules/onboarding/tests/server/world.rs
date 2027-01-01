// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, the other modules as the test plays them, and the
//! callers that the request layer would admit.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::sync::{Arc, Mutex, MutexGuard};

use kit_contract::shared::closure::Obligation;
use kit_contract::testing::Ask;
use kit_contract::{
    Admitted, Approval, Assurance, Call, Caller, Channel, Code, Declared, Device, Halted, Module,
    Principal, Refusal, Refused, UuidText, Value, Wire, testing,
};
use kit_db::{Cause, Context};
use kit_ids::{
    ApplicationId, BusinessDate, CaseId, CellId, DeviceId, Instant, OutletId, PartyId,
    SeededRandom, StaffId, SystemClock,
};
use kit_testdb::TestDb;
use onboarding::{
    Agents, BankCustomer, BankLink, Business, CheckAnswer, CheckRequest, Checks, Consents,
    DecideApplicationRequest, DecideApplicationResponse, EndStep, Identity, JourneyRule, Leaving,
    Messages, MinorRule, Notice, OnboardingApi, OnboardingDecision, OnboardingDocumentKind,
    OnboardingError, OnboardingLinkFactor, OnboardingModule, OnboardingStepData, Pack, Parties,
    PutJourneyRequest, Relations, ReviewRating, Rules, ScreenResult, Screening, Secrets, Settings,
    Silent, Staff, StartRequest, StartResponse, SubmitStepRequest, SubmitStepResponse, Vault,
    Wallets, op,
};

pub(crate) const OUTLET: &str = "agt_01jv000000e00800000000000g";
pub(crate) const PHONE: &str = "+999111222333";
pub(crate) const FIRST_STAFF: &str = testing::STAFF;
pub(crate) const OTHER_STAFF: &str = testing::OTHER_STAFF;
pub(crate) const SECOND_STAFF: &str = "stf_01jv000000e00800000000000k";
pub(crate) const DEVICE: &str = "dev_01jv000000e00800000000000d";
pub(crate) const OTHER_DEVICE: &str = "dev_01jv000000e00800000000000e";
pub(crate) const CELL: &str = "cel_01jv000000e00800000000000c";
const JPEG: &[u8] = &[0xff, 0xd8, 0xff, 0xe0, 1, 2, 3, 4];

/// The steps of the journey that the tests run.
pub(crate) const STEPS: &[&str] = &[
    "phone",
    "terms",
    "consents",
    "personal_data",
    "register",
    "face",
    "screening",
    "pin",
    "first_wallet",
    "done",
];

#[derive(Default)]
#[expect(clippy::struct_excessive_bools, reason = "switches of the test")]
pub(crate) struct State {
    pub(crate) pack: Option<Pack>,
    /// The countries that are served; nothing while nobody can say.
    pub(crate) places: Option<Vec<String>>,
    pub(crate) certified: bool,
    /// What the connector of a kind answers instead of passing.
    pub(crate) answers: BTreeMap<&'static str, CheckAnswer>,
    pub(crate) calls: Vec<&'static str>,
    pub(crate) codes: Vec<String>,
    pub(crate) notices: Vec<Notice>,
    pub(crate) parties: BTreeMap<ApplicationId, PartyId>,
    /// The person gave every consent before this application.
    pub(crate) agreed_before: bool,
    /// `consent` does not answer.
    pub(crate) consent_silent: bool,
    pub(crate) registered: Vec<Identity>,
    pub(crate) holders: BTreeMap<String, PartyId>,
    pub(crate) levels: BTreeMap<PartyId, String>,
    pub(crate) screen: Option<ScreenResult>,
    pub(crate) screened: usize,
    pub(crate) rating_high: Option<bool>,
    pub(crate) wallets: BTreeMap<ApplicationId, String>,
    pub(crate) opened: usize,
    /// The wallet is opened, but its answer is lost.
    pub(crate) wallet_silent: bool,
    pub(crate) level_down: bool,
    pub(crate) consents: Vec<(String, bool)>,
    pub(crate) objects: BTreeMap<String, Vec<u8>>,
    pub(crate) queued: Vec<i64>,
    pub(crate) overdue: usize,
    pub(crate) relative: Vec<StaffId>,
    pub(crate) delete_after: Option<BusinessDate>,
    pub(crate) obligations: Vec<Obligation>,
    /// Appear after the next answer about obligations.
    pub(crate) later: Vec<Obligation>,
    /// No participant says what is open.
    pub(crate) silent: bool,
    /// Modules named to staff because they do not answer.
    pub(crate) silent_told: Vec<String>,
    pub(crate) restricted: BTreeSet<CaseId>,
    pub(crate) restrict_down: bool,
    /// Every step that was asked for, with its key.
    pub(crate) asked: Vec<(EndStep, [u8; 16])>,
    /// Steps that had their effect, once for each key.
    pub(crate) ended: BTreeMap<[u8; 16], EndStep>,
    /// This step happens, but its answer is lost.
    pub(crate) lost: Option<EndStep>,
    pub(crate) history: Option<Instant>,
    pub(crate) related: Vec<StaffId>,
    pub(crate) held: usize,
    pub(crate) told: Vec<Notice>,
    pub(crate) rating: Option<ReviewRating>,
    pub(crate) level_sets: usize,
    pub(crate) bank: Vec<BankCustomer>,
    pub(crate) factors: usize,
    pub(crate) references: Vec<(PartyId, String)>,
    pub(crate) own_numbers: Vec<String>,
    pub(crate) register_born: Option<String>,
    /// People who may register a minor but are not this minor's guardian.
    pub(crate) no_guardian: bool,
    pub(crate) wards: Vec<(PartyId, PartyId)>,
    pub(crate) business: Option<Business>,
    /// The bank code that proves a link, instead of `proof-<reference>`.
    pub(crate) bank_code: Option<String>,
    /// The outlet where the agent works, instead of `OUTLET`.
    pub(crate) outlet: Option<String>,
    /// An image comes back as it is, for the samples that show it.
    pub(crate) unmarked: bool,
}

#[derive(Default)]
pub(crate) struct Fake(Mutex<State>);

impl Fake {
    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }
}

impl Checks for Fake {
    fn certified(&self) -> bool {
        self.state().certified
    }

    async fn check(&self, request: CheckRequest) -> CheckAnswer {
        tokio::task::yield_now().await;
        let mut state = self.state();
        state.calls.push(request.kind);
        if let Some(answer) = state.answers.get(request.kind) {
            return answer.clone();
        }
        let born = state.register_born.clone();
        CheckAnswer::Passed((request.kind == "register").then(|| Identity {
            number: request.identity_number.unwrap(),
            name: "Register Name".to_owned(),
            date_of_birth: born.unwrap_or_else(|| "1990-01-01".to_owned()),
        }))
    }
}

impl Rules for Fake {
    async fn pack(&self) -> Option<Pack> {
        self.state().pack.clone()
    }

    async fn place(&self, country: &str, _: Option<&str>) -> Option<Result<(), Refused>> {
        let served = self.state().places.clone()?;
        Some(if served.iter().any(|one| one == country) {
            Ok(())
        } else {
            Err(Refused::of(configuration::ConfigError::PlaceNotServed))
        })
    }
}

impl Parties for Fake {
    async fn prospect(&self, application: ApplicationId, _: &str, _: &str) -> Option<PartyId> {
        let mut state = self.state();
        let next = u8::try_from(state.parties.len()).unwrap();
        let party = if next == 0 {
            PartyId::parse(testing::PERSON).unwrap()
        } else {
            PartyId::from_bytes(uuid(next)).unwrap()
        };
        Some(*state.parties.entry(application).or_insert(party))
    }

    async fn record_register(&self, _: PartyId, data: &Identity) -> Option<()> {
        self.state().registered.push(data.clone());
        Some(())
    }

    async fn holder_of(&self, number: &str, except: PartyId) -> Option<Option<PartyId>> {
        let holder = self.state().holders.get(number).copied();
        Some(holder.filter(|held| *held != except))
    }

    async fn level_of(&self, party: PartyId) -> Option<String> {
        let level = self.state().levels.get(&party).cloned();
        Some(level.unwrap_or_else(|| "level0".to_owned()))
    }

    async fn activate(&self, _: PartyId) -> Option<()> {
        Some(())
    }

    async fn set_level(&self, party: PartyId, level: &str) -> Option<()> {
        let mut state = self.state();
        if state.level_down {
            return None;
        }
        state.level_sets += 1;
        state.levels.insert(party, level.to_owned());
        Some(())
    }
}

impl Screening for Fake {
    async fn screen(&self, _: PartyId) -> ScreenResult {
        let mut state = self.state();
        state.screened += 1;
        state.screen.unwrap_or(ScreenResult::Clear)
    }

    async fn rating(&self, _: PartyId) -> Option<ReviewRating> {
        self.state().rating
    }

    async fn high_rating(&self, _: PartyId) -> Option<bool> {
        self.state().rating_high
    }
}

impl Wallets for Fake {
    async fn open_first(&self, _: PartyId, application: ApplicationId) -> Option<String> {
        let mut state = self.state();
        if !state.wallets.contains_key(&application) {
            state.opened += 1;
            let wallet = format!("wallet-{}", state.opened);
            state.wallets.insert(application, wallet);
        }
        if state.wallet_silent {
            return None;
        }
        state.wallets.get(&application).cloned()
    }
}

impl Consents for Fake {
    async fn give(
        &self,
        _: PartyId,
        _: ApplicationId,
        _: Option<&str>,
        purpose: &str,
        version: &str,
    ) -> Option<()> {
        let mut state = self.state();
        if state.consent_silent {
            return None;
        }
        let given = match purpose {
            "terms" => (version.to_owned(), true),
            purpose => (purpose.to_owned(), false),
        };
        state.consents.push(given);
        Some(())
    }

    async fn agreed(&self, _: PartyId, purpose: &str) -> Option<bool> {
        let state = self.state();
        let given = state.consents.iter().any(|(what, _)| what == purpose);
        (!state.consent_silent).then_some(given || state.agreed_before)
    }
}

impl Messages for Fake {
    async fn send_code(&self, _: &str, code: &str) {
        self.state().codes.push(code.to_owned());
    }

    async fn notify(&self, _: ApplicationId, notice: Notice) {
        self.state().notices.push(notice);
    }

    async fn notify_party(&self, _: PartyId, notice: Notice) {
        self.state().told.push(notice);
    }
}

impl Vault for Fake {
    async fn put(&self, sealed: Vec<u8>) -> Option<String> {
        let mut state = self.state();
        let name = format!("object-{}", state.objects.len());
        state.objects.insert(name.clone(), sealed);
        Some(name)
    }

    async fn get(&self, reference: &str) -> Option<Vec<u8>> {
        self.state().objects.get(reference).cloned()
    }

    async fn delete(&self, reference: &str) -> Option<()> {
        self.state().objects.remove(reference);
        Some(())
    }

    fn watermark(&self, plain: &[u8], viewer: StaffId) -> Option<Vec<u8>> {
        if self.state().unmarked {
            return Some(plain.to_vec());
        }
        Some([plain, viewer.to_string().as_bytes()].concat())
    }

    async fn delete_after(&self) -> Option<BusinessDate> {
        self.state().delete_after
    }
}

impl Staff for Fake {
    async fn conflicted(
        &self,
        staff: StaffId,
        _: Option<PartyId>,
        _: ApplicationId,
    ) -> Option<bool> {
        Some(self.state().relative.contains(&staff))
    }

    async fn queue(&self, _: ApplicationId, _: Option<PartyId>, deadline: i64) -> Option<()> {
        self.state().queued.push(deadline);
        Some(())
    }

    async fn related(&self, staff: StaffId, _: PartyId) -> Option<bool> {
        Some(self.state().related.contains(&staff))
    }

    async fn closure_held(&self, _: CaseId) {
        self.state().held += 1;
    }

    async fn closure_silent(&self, _: CaseId, module: &str) {
        self.state().silent_told.push(module.to_owned());
    }

    async fn overdue(&self, _: ApplicationId) {
        self.state().overdue += 1;
    }
}

impl Leaving for Fake {
    async fn obligations(&self, _: PartyId) -> Result<Vec<Obligation>, Silent> {
        let mut state = self.state();
        if state.silent {
            return Err(Silent(vec![Module::Savings]));
        }
        let now = state.obligations.clone();
        let later = std::mem::take(&mut state.later);
        state.obligations.extend(later);
        Ok(now)
    }

    async fn restrict(&self, _: PartyId, closure: CaseId, on: bool) -> Option<()> {
        let mut state = self.state();
        if state.restrict_down {
            return None;
        }
        if on {
            state.restricted.insert(closure);
        } else {
            state.restricted.remove(&closure);
        }
        Some(())
    }

    async fn end(
        &self,
        step: EndStep,
        _: PartyId,
        _: CaseId,
        key: [u8; 16],
        history_until: Option<Instant>,
    ) -> Result<(), Silent> {
        let mut state = self.state();
        state.asked.push((step, key));
        state.ended.insert(key, step);
        state.history = history_until.or(state.history);
        if state.lost == Some(step) {
            return Err(Silent(vec![Module::Cards]));
        }
        Ok(())
    }
}

impl BankLink for Fake {
    async fn find_customers(
        &self,
        phone: &str,
        reference: Option<&str>,
    ) -> Option<Vec<BankCustomer>> {
        let state = self.state();
        let fits = |c: &&BankCustomer| reference.map_or(c.phone == phone, |r| c.reference == r);
        Some(state.bank.iter().filter(fits).cloned().collect())
    }

    async fn factor(
        &self,
        _: OnboardingLinkFactor,
        proof: Option<&str>,
        customer: Option<&str>,
    ) -> Option<bool> {
        let mut state = self.state();
        state.factors += 1;
        Some(customer.is_some_and(|c| {
            let wanted = state.bank_code.clone();
            proof == Some(wanted.unwrap_or_else(|| format!("proof-{c}")).as_str())
        }))
    }

    async fn record_bank_reference(&self, party: PartyId, reference: &str) -> Option<()> {
        let mut state = self.state();
        state.references.push((party, reference.to_owned()));
        Some(())
    }
}

impl Agents for Fake {
    async fn works_at(&self, _: PartyId, outlet: OutletId) -> Option<bool> {
        let at = self.state().outlet.clone();
        Some(outlet.to_string() == at.as_deref().unwrap_or(OUTLET))
    }

    async fn own_number(&self, _: &str, _: Option<OutletId>, phone: &str) -> Option<bool> {
        Some(self.state().own_numbers.iter().any(|own| own == phone))
    }
}

impl Relations for Fake {
    async fn look_up_business(&self, _: &str, _: &str) -> Option<Option<Business>> {
        Some(self.state().business.clone())
    }

    async fn organisation(&self, _: ApplicationId, _: &str) -> Option<PartyId> {
        Some(PartyId::parse("pty_01jv000000e00800000000000r").unwrap())
    }

    async fn guardian_proven(&self, _: PartyId, minor: Option<PartyId>) -> Option<bool> {
        Some(minor.is_none() || !self.state().no_guardian)
    }

    async fn add_guardian(&self, guardian: PartyId, minor: PartyId) -> Option<()> {
        self.state().wards.push((guardian, minor));
        Some(())
    }
}

fn uuid(last: u8) -> [u8; 16] {
    [1, 0x8f, 0, 0, 0, 0, 0x70, 0, 0x80, 0, 0, 0, 0, 0, 0, last]
}

pub(crate) fn day(text: &str) -> BusinessDate {
    BusinessDate::parse(text).unwrap()
}

pub(crate) fn pack() -> Pack {
    let owned = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let rule = |kind: &str, level: &str, mandatory: &[&str]| JourneyRule {
        kind: kind.to_owned(),
        level: level.to_owned(),
        mandatory: owned(mandatory),
        before: vec![("terms".to_owned(), "personal_data".to_owned())],
        ..JourneyRule::default()
    };
    Pack {
        country: "ZZ".to_owned(),
        levels: owned(&["level1", "level2", "level3"]),
        levels_used: owned(&["level1", "level2"]),
        journeys: vec![
            rule("new_customer", "level1", &["phone", "terms", "register"]),
            rule("upgrade", "level2", &["phone", "address"]),
            rule("link_customer", "level2", &["phone", "terms"]),
            rule("minor", "level1", &["phone", "terms", "register"]),
            rule("business", "level1", &["phone"]),
        ],
        link_levels: vec![("full".to_owned(), "level2".to_owned())],
        review_fallback_level: "level1".to_owned(),
        languages: owned(&["en"]),
        terms_version: "t1".to_owned(),
        purposes: ["marketing", "statistics", "biometric_check"]
            .map(|purpose| (purpose.to_owned(), "2".to_owned()))
            .to_vec(),
        minimum_age: 18,
        minor: Some(MinorRule {
            lowest_age: 12,
            guardian_below: 18,
        }),
        today: day("2026-03-02"),
        settings: Settings {
            code_length: 6,
            code_lifetime: 300_000,
            code_tries: 5,
            codes_per_day: 5,
            max_attempts: 3,
            application_lifetime: 2_592_000_000,
            unfinished_retention: 86_400_000,
            enquiry_interval: 300_000,
            staff_after: 3_600_000,
            check_wait: 86_400_000,
            review_deadline: 172_800_000,
            closure_wait: 1_209_600_000,
            closure_notice: 5_184_000_000,
            former_access: 31_536_000_000,
            assisted_per_day: 2,
            handover_lifetime: 604_800_000,
            review_days_high: 365,
            review_days_medium: 1095,
            review_days_low: 1826,
            review_reminder_days: 30,
            review_grace_days: 30,
            max_image_bytes: 100_000,
        },
    }
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) fake: Arc<Fake>,
    pub(crate) module: OnboardingModule<Fake>,
    keys: Mutex<u32>,
}

/// A customer before sign-in on a phone, or signed in.
#[derive(Clone, Copy)]
pub(crate) struct Phone {
    pub(crate) device: &'static str,
    pub(crate) level: Assurance,
    pub(crate) party: Option<PartyId>,
}

pub(crate) const MINE: Phone = Phone {
    device: DEVICE,
    level: Assurance::Al3,
    party: None,
};

pub(crate) const THEIRS: Phone = Phone {
    device: OTHER_DEVICE,
    level: Assurance::Al3,
    party: None,
};

pub(crate) fn code(text: &str) -> Code {
    Code::parse(text).unwrap()
}

pub(crate) fn text(value: &Value) -> OnboardingStepData {
    OnboardingStepData::accept(value.clone()).unwrap()
}

/// A whole picture in one part.
pub(crate) fn picture(content: &[u8], kind: OnboardingDocumentKind) -> OnboardingStepData {
    let sum = hex_of(aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, content).as_ref());
    text(&serde_json::json!({"file": {
        "position": 0, "content": base64(content), "kind": kind.write(),
        "mediaType": "ONBOARDING_MEDIA_TYPE_JPEG", "size": content.len().to_string(),
        "sha256": sum,
    }}))
}

pub(crate) fn selfie() -> OnboardingStepData {
    picture(JPEG, OnboardingDocumentKind::Selfie)
}

fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut v = 0_u32;
        for i in 0..3 {
            v = (v << 8) | u32::from(chunk.get(i).copied().unwrap_or(0));
        }
        for i in 0..4 {
            let letter = ABC[((v >> (18 - 6 * i)) & 0x3f) as usize];
            out.push(if i > chunk.len() {
                '='
            } else {
                char::from(letter)
            });
        }
    }
    out
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(onboarding::MIGRATIONS).await;
        let fake = Arc::new(Fake::default());
        {
            let mut state = fake.state();
            state.pack = Some(pack());
            state.places = Some(vec!["ZZ".to_owned()]);
            state.certified = true;
            state.rating_high = Some(false);
            state.delete_after = Some(day("2027-01-01"));
        }
        let module = OnboardingModule::new(
            Arc::clone(&fake),
            Arc::new(SystemClock),
            Arc::new(SeededRandom::new(7)),
            Secrets::new(&[1; 32], &[2; 32]).unwrap(),
        );
        let world = Self {
            db,
            fake,
            module,
            keys: Mutex::new(0),
        };
        world
            .journey("new", "level1", STEPS, "ONBOARDING_KIND_NEW_CUSTOMER", None)
            .await
            .unwrap();
        world
    }

    pub(crate) fn context(&self) -> Context {
        self.db.context("onboarding", "stf_1")
    }

    fn key(&self) -> UuidText {
        let mut keys = self.keys.lock().unwrap();
        *keys += 1;
        UuidText::parse(&format!("00000000-0000-4000-8000-{:012}", *keys)).unwrap()
    }

    pub(crate) fn call(&self, principal: Principal) -> Call {
        let deadline = Instant::from_unix_millis(4_102_444_800_000).unwrap();
        Call::new(principal, deadline).with_key(self.key())
    }

    pub(crate) fn customer<O: Declared>(&self, phone: Phone) -> Admitted<O> {
        let device = Device {
            id: DeviceId::parse(phone.device).unwrap(),
            assurance: phone.level,
        };
        let call = if let Some(party) = phone.party {
            // The sign-in of the person of the samples, or of another one.
            let mut ask = Ask::new(O::OPERATION, Caller::Customer).unwrap();
            let open = O::OPERATION
                .access
                .iter()
                .any(|a| a.caller == Caller::Customer && a.needs.contains(&Approval::None));
            if open {
                ask = ask.showing(&[Approval::Session]);
            }
            if party.to_string() != testing::PERSON {
                ask = ask.another();
            }
            let call = ask.call().unwrap();
            let principal = call.principal().clone().on_device(device);
            self.call(principal)
        } else {
            let cell = CellId::parse(CELL).unwrap();
            let principal = Principal::nobody(cell, Channel::App, Caller::Customer).unwrap();
            self.call(principal.on_device(device))
        };
        Admitted::check(&call).unwrap()
    }

    /// A person of the staff; the second person of a decision is always the same one.
    pub(crate) fn staff<O: Declared>(&self, who: &str, second: bool) -> Admitted<O> {
        let mut approval = vec![Approval::Permission, Approval::Reason];
        if second {
            approval = vec![Approval::FourEyes, Approval::Reason];
        }
        let mut ask = Ask::new(O::OPERATION, Caller::Staff)
            .unwrap()
            .showing(&approval);
        if who != FIRST_STAFF {
            ask = ask.another();
        }
        let principal = ask.call().unwrap().principal().clone();
        Admitted::check(&self.call(principal)).unwrap()
    }

    pub(crate) async fn journey(
        &self,
        name: &str,
        level: &str,
        steps: &[&str],
        kind: &str,
        etag: Option<&str>,
    ) -> Result<(), Refusal<OnboardingError>> {
        let steps: Vec<Value> = steps
            .iter()
            .map(|s| serde_json::json!({"code": s, "optional": *s == "consents"}))
            .collect();
        let mut written = serde_json::json!({
            "code": name, "country": "ZZ", "kind": kind, "targetLevel": level,
            "steps": steps, "effectiveFrom": "2026-03-02",
        });
        if let Some(etag) = etag {
            written["etag"] = Value::from(etag);
        }
        let request = PutJourneyRequest::accept(written).unwrap();
        let admitted = self.staff::<op::PutJourney>(FIRST_STAFF, true);
        let mut context = self.context();
        context
            .transaction_boxed(Cause::operation("onboarding.PutJourney"), |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(async move {
                    Ok::<_, kit_db::DbError>(self.module.put_journey(tx, admitted, request).await)
                })
            })
            .await
            .unwrap()
            .map(|_| ())
    }

    pub(crate) async fn start(&self, phone: Phone, number: &str) -> Result<StartResponse, String> {
        let request = StartRequest::accept(serde_json::json!({
            "kind": "ONBOARDING_KIND_NEW_CUSTOMER", "targetLevel": "level1", "phone": number,
        }))
        .unwrap();
        let admitted = self.customer::<op::Start>(phone);
        let mut context = self.context();
        self.module
            .start(&mut context, &admitted, request)
            .await
            .map_err(|refused| format!("{refused:?}"))
    }

    pub(crate) async fn submit(
        &self,
        phone: Phone,
        id: ApplicationId,
        step: &str,
        data: Option<OnboardingStepData>,
    ) -> Result<SubmitStepResponse, String> {
        let request = SubmitStepRequest {
            application_id: id,
            step_code: code(step),
            data,
        };
        let admitted = self.customer::<op::SubmitStep>(phone);
        let mut context = self.context();
        self.module
            .submit_step(&mut context, &admitted, request)
            .await
            .map_err(|refused| format!("{refused:?}"))
    }

    pub(crate) fn last_code(&self) -> String {
        self.fake.state().codes.last().unwrap().clone()
    }

    pub(crate) async fn prove(&self, phone: Phone, id: ApplicationId) -> SubmitStepResponse {
        let data = text(&serde_json::json!({"phoneCode": {"code": self.last_code()}}));
        self.submit(phone, id, "phone", Some(data)).await.unwrap()
    }

    /// An application whose number is proven.
    pub(crate) async fn begun(&self, phone: Phone, number: &str) -> ApplicationId {
        let id = self.start(phone, number).await.unwrap().application_id;
        self.prove(phone, id).await;
        id
    }

    pub(crate) fn data(step: &str, number: &str) -> Option<OnboardingStepData> {
        let value = match step {
            "terms" => serde_json::json!({"terms": {"termsVersion": "t1"}}),
            "consents" => serde_json::json!({"consents": {
                "purposes": ["statistics", "biometric_check"], "textVersions": ["2", "2"]}}),
            "personal_data" => serde_json::json!({"person": {
                "name": {"displayName": "Typed Name"}, "dateOfBirth": "1990-01-01"}}),
            "register" => serde_json::json!({"identity": {"identityNumber": number}}),
            "address" => serde_json::json!({"address": {"country": "ZZ", "town": "Town"}}),
            "face" => return Some(selfie()),
            _ => return None,
        };
        Some(text(&value))
    }

    /// Gives the data steps up to and without the named one.
    pub(crate) async fn give_until(
        &self,
        phone: Phone,
        id: ApplicationId,
        number: &str,
        until: &str,
    ) {
        for step in ["terms", "consents", "personal_data", "register", "face"] {
            if step == until {
                return;
            }
            self.submit(phone, id, step, Self::data(step, number))
                .await
                .unwrap();
        }
    }

    pub(crate) async fn applied(
        &self,
        phone: Phone,
        phone_number: &str,
        number: &str,
    ) -> ApplicationId {
        let id = self.begun(phone, phone_number).await;
        self.give_until(phone, id, number, "").await;
        id
    }

    pub(crate) fn party(&self, id: ApplicationId) -> PartyId {
        self.fake.state().parties[&id]
    }

    pub(crate) fn state_of(&self, id: ApplicationId) -> String {
        self.column(id, "state")
    }

    pub(crate) fn column(&self, id: ApplicationId, column: &str) -> String {
        self.db.ask(&format!(
            "SELECT {column} FROM onboarding.application WHERE id = '{}'",
            hex(id)
        ))
    }

    /// What the events of identity would do after the PIN and the phone are set.
    pub(crate) async fn pin_and_device(&self, id: ApplicationId) {
        let party = self.party(id);
        let mut context = self.context();
        self.module.pin_changed(&mut context, party).await.unwrap();
        self.module
            .device_registered(&mut context, party)
            .await
            .unwrap();
    }

    /// Changes rows as the administrator, to let time pass.
    pub(crate) fn tamper(&self, statement: &str) {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'onboarding.SubmitStep', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        self.db
            .psql("postgres", &["BEGIN", cause, statement, "COMMIT"])
            .unwrap();
    }

    /// The statement is refused for the role of the module.
    pub(crate) fn denied_to_module(&self, statement: &str) {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'onboarding.SubmitStep', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE onboarding_write";
        let run = ["BEGIN", cause, role, statement, "COMMIT"];
        assert!(self.db.psql("postgres", &run).is_err(), "{statement}");
    }

    pub(crate) async fn sweep(&self) {
        self.module.sweep(&mut self.context()).await.unwrap();
    }

    pub(crate) async fn decide(
        &self,
        id: ApplicationId,
        decision: OnboardingDecision,
        who: &str,
        second: bool,
        etag: &str,
    ) -> Result<DecideApplicationResponse, String> {
        let request = DecideApplicationRequest {
            application_id: id,
            decision,
            reason_code: code("checked"),
            step_codes: if decision == OnboardingDecision::FurtherStep {
                vec![code("face")]
            } else {
                Vec::new()
            },
            etag: kit_contract::Token::parse(etag).unwrap(),
        };
        let admitted = self.staff::<op::DecideApplication>(who, second);
        let mut context = self.context();
        context
            .transaction_boxed(Cause::operation("onboarding.DecideApplication"), |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(async move {
                    let done = self.module.decide_application(tx, admitted, request).await;
                    match done {
                        Ok(done) => Ok(Ok(done)),
                        // A refused change is rolled back, as the request layer does.
                        Err(refused) => Err(Stop::Refused(format!("{refused:?}"))),
                    }
                })
            })
            .await
            .unwrap_or_else(|stop: Stop| match stop {
                Stop::Refused(text) => Err(text),
                Stop::Database(error) => Err(format!("{error:?}")),
                Stop::Halted(halted) => Err(format!("{halted:?}")),
            })
    }
}

#[derive(Debug)]
pub(crate) enum Stop {
    Refused(String),
    /// A refusal as the interface names it.
    Halted(Halted),
    Database(kit_db::DbError),
}

impl From<kit_db::DbError> for Stop {
    fn from(error: kit_db::DbError) -> Self {
        Self::Database(error)
    }
}

pub(crate) fn hex(id: ApplicationId) -> String {
    hex_of(&id.to_bytes())
}

pub(crate) fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, b| {
        write!(out, "{b:02x}").unwrap();
        out
    })
}

/// Whether a refusal carries this code.
pub(crate) fn refused_with<T: core::fmt::Debug>(result: Result<T, String>, reason: &str) {
    let text = result.unwrap_err();
    assert!(text.contains(reason), "{reason}: {text}");
}

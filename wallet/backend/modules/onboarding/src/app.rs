// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! An application and its steps as the database holds them.

use kit_contract::{Code, Value, Wire};
use kit_db::{RowId, Rx, Tx};
use kit_ids::{ApplicationId, Instant, PartyId};

use crate::fault::Fault;
use crate::queries::{FindJourney, ListSteps, LockApplication, ReadApplication, SaveApplication};
use crate::{OnboardingJourneyStep, OnboardingKind, OnboardingState};

/// One application.
#[derive(Clone)]
#[expect(clippy::struct_excessive_bools, reason = "the columns of its row")]
pub(crate) struct App {
    pub(crate) id: ApplicationId,
    pub(crate) kind: OnboardingKind,
    pub(crate) party: Option<PartyId>,
    pub(crate) phone_hash: Option<Vec<u8>>,
    pub(crate) masked: Option<String>,
    pub(crate) device: Option<String>,
    pub(crate) level: String,
    pub(crate) journey: String,
    pub(crate) journey_version: i32,
    pub(crate) state: OnboardingState,
    pub(crate) reason: Option<String>,
    pub(crate) channel: String,
    pub(crate) screening: Option<String>,
    pub(crate) two_person: bool,
    pub(crate) identity: Option<Vec<u8>>,
    pub(crate) token: Option<Vec<u8>>,
    pub(crate) pin: bool,
    pub(crate) registered: bool,
    pub(crate) decided_by: Option<String>,
    pub(crate) wallet: Option<String>,
    pub(crate) level_set: bool,
    pub(crate) review_due: Option<i64>,
    pub(crate) queued: bool,
    pub(crate) purged: bool,
    pub(crate) created: i64,
    pub(crate) updated: i64,
    pub(crate) expires: i64,
    /// `expires_at` has passed, by the time of the database.
    pub(crate) expired: bool,
    /// The review deadline has passed.
    pub(crate) late: bool,
    pub(crate) version: i64,
    /// The agent or staff person who captured the application.
    pub(crate) assisted_by: Option<String>,
    pub(crate) outlet: Option<String>,
    /// The sealed reference of the bank customer of a link.
    pub(crate) bank: Option<Vec<u8>>,
    /// The guardian of a minor, or who acts for an organisation.
    pub(crate) acting: Option<String>,
}

const DAMAGED: Fault = Fault::Damaged("application");

fn text(row: &Value, name: &str) -> Result<String, Fault> {
    maybe(row, name).ok_or(DAMAGED)
}

fn maybe(row: &Value, name: &str) -> Option<String> {
    row.get(name).and_then(Value::as_str).map(str::to_owned)
}

fn number(row: &Value, name: &str) -> Result<i64, Fault> {
    row.get(name).and_then(Value::as_i64).ok_or(DAMAGED)
}

fn flag(row: &Value, name: &str) -> Result<bool, Fault> {
    row.get(name).and_then(Value::as_bool).ok_or(DAMAGED)
}

fn bytes(row: &Value, name: &str) -> Result<Option<Vec<u8>>, Fault> {
    maybe(row, name)
        .map(|hex| from_hex(&hex).ok_or(DAMAGED))
        .transpose()
}

pub(crate) fn from_hex(hex: &str) -> Option<Vec<u8>> {
    hex.as_bytes()
        .chunks(2)
        .map(|pair| {
            let pair = core::str::from_utf8(pair).ok().filter(|p| p.len() == 2)?;
            u8::from_str_radix(pair, 16).ok()
        })
        .collect()
}

/// The bytes of a UUID in its usual text form.
pub(crate) fn row_of(uuid: &str) -> Option<RowId> {
    let digits: String = uuid.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&digits, 16).ok()?;
    Some(RowId::new(number.to_be_bytes()))
}

pub(crate) fn row(id: ApplicationId) -> RowId {
    RowId::new(id.to_bytes())
}

pub(crate) fn application_of(id: RowId) -> Result<ApplicationId, Fault> {
    ApplicationId::from_bytes(*id.as_bytes()).map_err(|_| DAMAGED)
}

pub(crate) fn code(text: &str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| Fault::Damaged("code"))
}

pub(crate) fn instant(millis: i64) -> Result<Instant, Fault> {
    Instant::from_unix_millis(millis).map_err(|_| Fault::Damaged("instant"))
}

impl App {
    fn parse(json: &str) -> Result<Self, Fault> {
        let v: Value = serde_json::from_str(json).map_err(|_| DAMAGED)?;
        let id = row_of(&text(&v, "id")?).ok_or(DAMAGED)?;
        let party = maybe(&v, "party")
            .map(|p| PartyId::parse(&p).map_err(|_| DAMAGED))
            .transpose()?;
        Ok(Self {
            id: application_of(id)?,
            kind: OnboardingKind::of(&text(&v, "kind")?).ok_or(DAMAGED)?,
            party,
            phone_hash: bytes(&v, "phoneHash")?,
            masked: maybe(&v, "masked"),
            device: maybe(&v, "device"),
            level: text(&v, "level")?,
            journey: text(&v, "journey")?,
            journey_version: i32::try_from(number(&v, "journeyVersion")?).map_err(|_| DAMAGED)?,
            state: OnboardingState::of(&text(&v, "state")?).ok_or(DAMAGED)?,
            reason: maybe(&v, "reason"),
            channel: text(&v, "channel")?,
            screening: maybe(&v, "screening"),
            two_person: flag(&v, "twoPerson")?,
            identity: bytes(&v, "identity")?,
            token: bytes(&v, "token")?,
            pin: flag(&v, "pin")?,
            registered: flag(&v, "registered")?,
            decided_by: maybe(&v, "decidedBy"),
            wallet: maybe(&v, "wallet"),
            level_set: flag(&v, "levelSet")?,
            review_due: v.get("reviewDue").and_then(Value::as_i64),
            queued: flag(&v, "queued")?,
            purged: flag(&v, "purged")?,
            created: number(&v, "created")?,
            updated: number(&v, "updated")?,
            expires: number(&v, "expires")?,
            expired: flag(&v, "expired")?,
            late: flag(&v, "late")?,
            version: number(&v, "version")?,
            assisted_by: maybe(&v, "assistedBy"),
            outlet: maybe(&v, "outlet"),
            bank: bytes(&v, "bank")?,
            acting: maybe(&v, "acting"),
        })
    }

    /// Whether an organisation is registered.
    pub(crate) fn of_organisation(&self) -> bool {
        use OnboardingKind as K;
        matches!(self.kind, K::Agent | K::Merchant | K::Business)
    }

    pub(crate) fn is_final(&self) -> bool {
        use OnboardingState as S;
        matches!(
            self.state,
            S::Completed | S::Refused | S::Abandoned | S::Expired
        )
    }

    /// Whether the time limit applies and has passed (`ONB-007`).
    pub(crate) fn has_run_out(&self) -> bool {
        use OnboardingState as S;
        self.expired && matches!(self.state, S::Started | S::Collecting | S::Approved)
    }

    /// Writes what can change of a locked application.
    pub(crate) async fn save(&self, tx: &mut Tx<'_>) -> Result<(), Fault> {
        let party = self.party.map(|p| p.to_string());
        tx.run::<SaveApplication>((
            row(self.id),
            self.state.code(),
            self.reason.as_deref(),
            party.as_deref(),
            self.device.as_deref(),
            self.screening.as_deref(),
            self.two_person,
            self.identity.as_deref(),
            self.token.as_deref(),
            self.pin,
            self.registered,
            self.decided_by.as_deref(),
            self.wallet.as_deref(),
            self.level_set,
            self.queued,
        ))
        .await?;
        Ok(())
    }
}

/// The application, locked until the transaction ends.
pub(crate) async fn lock_app(tx: &mut Tx<'_>, id: ApplicationId) -> Result<Option<App>, Fault> {
    let rows = tx.lock::<LockApplication>(&[row(id)]).await?;
    rows.first().map(|r| App::parse(&r.0)).transpose()
}

pub(crate) async fn read_app(rx: &mut Rx<'_>, id: ApplicationId) -> Result<Option<App>, Fault> {
    let found = rx.optional::<ReadApplication>((row(id),)).await?;
    found.map(|r| App::parse(&r.0)).transpose()
}

/// A step as it is stored.
#[derive(Clone)]
pub(crate) struct Step {
    pub(crate) code: String,
    pub(crate) status: String,
    pub(crate) data: Option<Vec<u8>>,
    pub(crate) done_at: Option<i64>,
    pub(crate) valid_until: Option<i64>,
    pub(crate) stale: bool,
}

type StepRow = (
    String,
    String,
    Option<Vec<u8>>,
    Option<i64>,
    Option<i64>,
    bool,
);

fn steps_of(rows: Vec<StepRow>) -> Vec<Step> {
    rows.into_iter()
        .map(|(code, status, data, done_at, valid_until, stale)| Step {
            code,
            status,
            data,
            done_at,
            valid_until,
            stale,
        })
        .collect()
}

pub(crate) async fn steps(tx: &mut Tx<'_>, id: ApplicationId) -> Result<Vec<Step>, Fault> {
    Ok(steps_of(tx.all::<ListSteps>((row(id),)).await?))
}

pub(crate) async fn read_steps(rx: &mut Rx<'_>, id: ApplicationId) -> Result<Vec<Step>, Fault> {
    Ok(steps_of(rx.all::<ListSteps>((row(id),)).await?))
}

/// Whether a step need not be asked for again (`ONB-004`).
pub(crate) fn is_done(steps: &[Step], code: &str) -> bool {
    steps
        .iter()
        .any(|s| s.code == code && !s.stale && matches!(s.status.as_str(), "done" | "skipped"))
}

/// The first step of the journey that is still open.
pub(crate) fn next_step<'a>(
    journey: &'a [OnboardingJourneyStep],
    steps: &[Step],
) -> Option<&'a str> {
    journey
        .iter()
        .map(|step| step.code.as_str())
        .find(|code| !is_done(steps, code))
}

/// Whether everything that the applicant has to give is there.
pub(crate) fn all_given(journey: &[OnboardingJourneyStep], steps: &[Step]) -> bool {
    journey
        .iter()
        .filter(|s| !s.optional && !crate::rules::SYSTEM_STEPS.contains(&s.code.as_str()))
        .all(|s| is_done(steps, s.code.as_str()))
}

/// Whether every step before this one that must be done is done (`WLT-1454`).
pub(crate) fn in_order(journey: &[OnboardingJourneyStep], steps: &[Step], wanted: &str) -> bool {
    journey
        .iter()
        .take_while(|s| s.code.as_str() != wanted)
        .filter(|s| !s.optional && !crate::rules::SYSTEM_STEPS.contains(&s.code.as_str()))
        .all(|s| is_done(steps, s.code.as_str()))
}

pub(crate) fn journey_of(json: &str) -> Result<Vec<OnboardingJourneyStep>, Fault> {
    let value: Value = serde_json::from_str(json).map_err(|_| Fault::Damaged("journey"))?;
    let list = value.as_array().ok_or(Fault::Damaged("journey"))?;
    list.iter()
        .map(|step| {
            OnboardingJourneyStep::accept(step.clone()).map_err(|_| Fault::Damaged("journey"))
        })
        .collect()
}

/// The journey fixed at the start, with the steps that became mandatory since (`ONB-002`).
pub(crate) fn with_added(
    mut journey: Vec<OnboardingJourneyStep>,
    added: &[String],
) -> Result<Vec<OnboardingJourneyStep>, Fault> {
    for new in added {
        if journey.iter().all(|s| s.code.as_str() != new) {
            let at = journey
                .iter()
                .position(|s| crate::rules::SYSTEM_STEPS.contains(&s.code.as_str()))
                .unwrap_or(journey.len());
            let step = OnboardingJourneyStep {
                code: code(new)?,
                optional: false,
            };
            journey.insert(at, step);
        }
    }
    Ok(journey)
}

/// The stored journey of an application.
pub(crate) async fn stored_journey(
    tx: &mut Tx<'_>,
    app: &App,
) -> Result<Vec<OnboardingJourneyStep>, Fault> {
    let params = (app.journey.as_str(), app.journey_version);
    let found = tx.optional::<FindJourney>(params).await?;
    journey_of(&found.ok_or(Fault::Damaged("journey"))?.0)
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The institution of the cell, its checklist and its states (CFG-091 to 095).

use kit_contract::{Admitted, Country, Halt, PersonalText, Refusal};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::InstitutionId;

use crate::activate::halt;
use crate::life::Fault;
use crate::module::{
    Configuration, Stop, code, damaged, database, etag, etag_number, in_force, read,
};
use crate::queries::{Institution, Move, NewInstitution, Newest, Switches};
use crate::{
    ConfigChecklistItem, ConfigChecklistState, ConfigDocument, ConfigError, ConfigEvent,
    ConfigFeature, ConfigInstitution, ConfigInstitutionState as State,
    ConfigInstitutionStatusChanged, base64, op,
};

/// What the owner modules, the guard, the watch and the recovery report. No person sets an item.
pub trait Reports: Send + Sync {
    /// Whether an item of the checklist is passed; nothing while nobody has reported.
    fn item(&self, item: &str) -> Option<bool>;
    /// Whether no balance, open movement or open loan is left.
    fn nothing_left(&self) -> Option<bool>;
}

/// Before anybody reports: every item is open and something may be left.
pub struct Unreported;

impl Reports for Unreported {
    fn item(&self, _: &str) -> Option<bool> {
        None
    }
    fn nothing_left(&self) -> Option<bool> {
        None
    }
}

/// The items of the checklist. The first two this module works out itself.
pub const CHECKLIST: &[&str] = &[
    "country_pack",
    "limits_verified",
    "connectors_passed",
    "terms_uploaded",
    "staff_roles_filled",
    "reports_set",
    "guard_policy_signed",
    "watch_drills_passed",
    "roots_second_place",
    "restore_replay_passed",
];

/// What the release line gives when it builds a cell.
#[derive(Clone, Debug)]
pub struct Setup {
    /// The code, never reused.
    pub code: String,
    /// The name of the organisation.
    pub legal_name: String,
    /// The country.
    pub country: String,
    /// The organisation in the plugin platform.
    pub organisation_ref: String,
}

pub(crate) const fn state_word(state: State) -> &'static str {
    match state {
        State::Created => "created",
        State::Configuring => "configuring",
        State::Testing => "testing",
        State::Live => "live",
        State::Suspended => "suspended",
        State::Closing => "closing",
        State::Closed => "closed",
    }
}

pub(crate) fn state_of(word: &str) -> Option<State> {
    [
        State::Created,
        State::Configuring,
        State::Testing,
        State::Live,
        State::Suspended,
        State::Closing,
        State::Closed,
    ]
    .into_iter()
    .find(|s| state_word(*s) == word)
}

fn allowed(from: State, to: State) -> bool {
    use State::{Closed, Closing, Configuring, Created, Live, Suspended, Testing};
    matches!(
        (from, to),
        (Created, Configuring)
            | (Configuring, Testing)
            | (Testing, Configuring | Live)
            | (Live, Suspended | Closing)
            | (Suspended, Live | Closing)
            | (Closing, Closed)
    )
}

/// One request to move the institution.
struct Asked {
    to: State,
    tag: i64,
    by: String,
    second: Option<String>,
    reason: String,
    closing: Option<String>,
}

impl Configuration {
    /// Writes the institution of a new cell. A repeat with the same code continues and creates
    /// nothing twice (CFG-091).
    ///
    /// # Errors
    /// `WLT-1567` for another code, or once the set-up has ended; the database.
    pub async fn set_up(
        &self,
        ctx: &mut Context,
        setup: &Setup,
    ) -> Result<(), Refusal<ConfigError>> {
        let cell = &self.reader.trust().cell().institution;
        let id = RowId::new(InstitutionId::parse(cell).map_err(damaged)?.to_bytes());
        let boundary = Boundary::new("config.SetUp", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let done: Result<_, Fault> = ctx
            .transaction_boxed(Cause::operation("config.SetInstitutionStatus"), move |tx| {
                let setup = setup.clone();
                Box::pin(async move {
                    let params = (
                        id,
                        &*setup.code,
                        &*setup.legal_name,
                        &*setup.country,
                        &*setup.organisation_ref,
                    );
                    tx.run::<NewInstitution>(params).await?;
                    let found = tx.optional::<Institution>(()).await?;
                    let same = found.is_some_and(|row| row.1 == setup.code && row.5 == "created");
                    if same {
                        Ok(())
                    } else {
                        Err(Fault::Stopped(ConfigError::InstitutionExists.into()))
                    }
                })
            })
            .await;
        match done {
            Ok(()) => Ok(()),
            Err(Fault::Stopped(stop)) => Err(stop),
            Err(Fault::Database(error)) => Err(database(error)),
        }
    }

    /// Every item, worked out now (CFG-092).
    async fn checklist(&self, tx: &mut Tx<'_>) -> Result<Vec<ConfigChecklistItem>, Fault> {
        let documents = in_force(tx).await?;
        let pack = self.reader.pack();
        let chosen = documents.iter().any(|((kind, _), d)| {
            kind == "institution"
                && d.get("packVersion").and_then(serde_json::Value::as_str) == Some(&pack.version)
        });
        let verified = pack.unverified(&self.today()).next().is_none();
        let mut items = Vec::new();
        for item in CHECKLIST {
            let found = match *item {
                "country_pack" => Some(chosen),
                "limits_verified" => Some(verified),
                other => self.reports.item(other),
            };
            items.push(ConfigChecklistItem {
                item: code(item)?,
                state: match found {
                    Some(true) => ConfigChecklistState::Passed,
                    Some(false) => ConfigChecklistState::Failed,
                    None => ConfigChecklistState::Open,
                },
                evidence_ref: None,
                at: Some(self.clock.now()),
            });
        }
        // A law that no program knows weighs as much as a missing one (CFG-114).
        for key in crate::checks::without_effect(&self.today(), pack, &documents) {
            items.push(ConfigChecklistItem {
                item: code(&key)?,
                state: ConfigChecklistState::Failed,
                evidence_ref: None,
                at: Some(self.clock.now()),
            });
        }
        Ok(items)
    }

    async fn institution_shown(&self, tx: &mut Tx<'_>) -> Result<ConfigInstitution, Fault> {
        let found = tx.optional::<Institution>(()).await?;
        let found = found.ok_or_else(|| Fault::Stopped(GeneralError::NotFound.into()))?;
        let (id, short, legal_name, country, organisation, state, functions, tag) = found;
        Ok(ConfigInstitution {
            id: InstitutionId::from_bytes(*id.as_bytes()).map_err(damaged)?,
            code: code(&short)?,
            legal_name: PersonalText::new(legal_name),
            country: Country::parse(&country).map_err(damaged)?,
            organisation_ref: code(&organisation)?,
            state: state_of(&state).ok_or_else(|| damaged(()))?,
            checklist: self.checklist(tx).await?,
            suspended_functions: functions
                .iter()
                .map(|f| code(f))
                .collect::<Result<_, _>>()?,
            etag: etag(tag)?,
        })
    }

    async fn moved(&self, tx: &mut Tx<'_>, asked: &Asked) -> Result<ConfigInstitution, Fault> {
        let shown = self.institution_shown(tx).await?;
        let stop = |stop: Stop| Err(Fault::Stopped(stop));
        if etag_number(&shown.etag)? != asked.tag {
            return stop(GeneralError::ChangedMeanwhile.into());
        }
        let to = asked.to;
        if !allowed(shown.state, to) {
            return stop(ConfigError::InstitutionState.into());
        }
        let open = |i: &&ConfigChecklistItem| i.state != ConfigChecklistState::Passed;
        if shown.state == State::Testing && to == State::Live {
            let items: Vec<_> = shown
                .checklist
                .iter()
                .filter(open)
                .map(|i| i.item.clone())
                .collect();
            if !items.is_empty() {
                return stop(ConfigError::ChecklistIncomplete { items }.into());
            }
        }
        let chosen = || {
            shown
                .checklist
                .iter()
                .any(|i| i.item.as_str() == "country_pack" && !open(&i))
        };
        let released = tx.optional::<Newest>(()).await?.is_some_and(|(n,)| n > 0);
        if to == State::Testing && !(released && chosen()) {
            return stop(ConfigError::InstitutionState.into());
        }
        if to == State::Closed && self.reports.nothing_left() != Some(true) {
            return stop(ConfigError::InstitutionState.into());
        }
        let params = (
            asked.tag,
            state_word(to),
            &*asked.by,
            asked.second.as_deref(),
            &*asked.reason,
            asked.closing.as_deref(),
        );
        if tx.optional::<Move>(params).await?.is_none() {
            return stop(GeneralError::ChangedMeanwhile.into());
        }
        let event = ConfigEvent::InstitutionStatusChanged(ConfigInstitutionStatusChanged {
            institution_id: shown.id,
            old_state: shown.state,
            new_state: to,
        });
        kit_events::write(tx, shown.id, &event).await?;
        self.institution_shown(tx).await
    }

    pub(crate) async fn set_status(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetInstitutionStatus>,
        request: crate::SetInstitutionStatusRequest,
    ) -> Result<crate::SetInstitutionStatusResponse, Halt<ConfigError>> {
        let refused = |e: GeneralError| Halt::from(Refusal::from(e));
        let signed = admitted.evidence().signed();
        let signed = signed.filter(|_| admitted.holds("wallet.config.institution"));
        let signed = signed.ok_or_else(|| refused(GeneralError::NotAllowed))?;
        let to = request.state;
        if to == State::Closing && request.closing_date.is_none() {
            return Err(refused(GeneralError::InvalidRequest {
                field: "closing_date",
            }));
        }
        let asked = std::sync::Arc::new(Asked {
            to,
            tag: etag_number(&request.etag).map_err(Halt::from)?,
            by: signed.staff().to_string(),
            second: signed.second().map(|s| s.to_string()),
            reason: read(&request.reason).to_owned(),
            closing: request.closing_date.map(|d| d.to_string()),
        });
        let two = matches!(to, State::Live | State::Suspended | State::Closing);
        if two && asked.second.is_none() {
            return Err(refused(GeneralError::ApprovalRequired));
        }
        let boundary = Boundary::new("config.SetStatus", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let done: Result<_, Fault> = ctx
            .transaction_boxed(Cause::operation("config.SetInstitutionStatus"), move |tx| {
                let asked = asked.clone();
                Box::pin(async move { self.moved(tx, &asked).await })
            })
            .await;
        halt(done).map(|institution| crate::SetInstitutionStatusResponse { institution })
    }

    async fn all_of_the_institution(
        &self,
        tx: &mut Tx<'_>,
    ) -> Result<crate::GetInstitutionResponse, Fault> {
        let institution = self.institution_shown(tx).await?;
        let mut features = Vec::new();
        for (name, off, by, reason, at, change) in tx.all::<Switches>(()).await? {
            // A clearing that this program does not believe leaves the feature off.
            let off = off || self.reader.switched_off(&name);
            let change =
                change.and_then(|c| kit_ids::StaffChangeId::from_bytes(*c.as_bytes()).ok());
            features.push(ConfigFeature {
                on: !off
                    && self.reader.feature(
                        &name,
                        crate::capabilities::Person::default(),
                        &self.today(),
                    ),
                name: code(&name)?,
                emergency_off: off,
                by: kit_ids::StaffId::parse(&by).ok(),
                reason: Some(PersonalText::new(reason)),
                at: kit_ids::Instant::parse(&at).ok(),
                change_id: change,
            });
        }
        let snapshot = self.reader.snapshot();
        let found = snapshot
            .documents
            .iter()
            .find(|((k, _), _)| k == "calendar");
        let calendar =
            match found.and_then(|(key, v)| snapshot.versions.get(key).map(|s| (key, v, s))) {
                None => None,
                Some((key, value, stored)) => {
                    let content = crate::json::canonical(value);
                    let hash = crate::sign::hash_hex(content.as_bytes());
                    Some(ConfigDocument {
                        version_id: crate::module::id(stored.id)?,
                        kind: code(&key.0)?,
                        name: code(&key.1)?,
                        number: u64::try_from(stored.number).map_err(damaged)?,
                        schema_version: crate::schema::SCHEMA_VERSION,
                        content: base64::encode(content.as_bytes())?,
                        content_hash: kit_contract::Hash::parse(&hash).map_err(damaged)?,
                    })
                }
            };
        Ok(crate::GetInstitutionResponse {
            institution,
            features,
            notices: self.reader.notices(self.clock.now()),
            calendar,
        })
    }

    pub(crate) async fn get_all(
        &self,
        ctx: &mut Context,
    ) -> Result<crate::GetInstitutionResponse, Stop> {
        let boundary = Boundary::new("config.GetAll", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let done: Result<_, Fault> = ctx
            .transaction_boxed(Cause::operation("config.GetInstitution"), move |tx| {
                Box::pin(self.all_of_the_institution(tx))
            })
            .await;
        match done {
            Ok(all) => Ok(all),
            Err(Fault::Stopped(stop)) => Err(stop),
            Err(Fault::Database(error)) => Err(database(error)),
        }
    }
}

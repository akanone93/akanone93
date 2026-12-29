// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Data incidents (CNS-080 to 085).

use kit_contract::{Admitted, Approval, Declared, Wire};
use kit_db::{At, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{ConsentId, Instant};

use crate::fault::{Fault, read};
use crate::give::word;
use crate::hold::{staff, text};
use crate::informed::{NOTICE, Told};
use crate::module::ConsentModule;
use crate::once::row_of;
use crate::privacy::uuid;
use crate::queries::{
    AddIncident, Incident, IncidentMeta, LockIncident, OpenStepCount, OpenSteps, SendStep,
    StepSent, UpdateIncidentRow,
};
use crate::{
    ConsentError, ConsentIncident, RecordIncidentRequest, RecordIncidentResponse,
    UpdateIncidentRequest, UpdateIncidentResponse, op,
};

/// When a notice of the country pack is due (`incidents.steps`, CNS-085).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    /// At once.
    WithoutDelay,
    /// Hours after the incident was found.
    Hours(u32),
    /// Business days after it.
    BusinessDays(u32),
    /// Months after it.
    Months(u32),
}

/// One notice that the country pack asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepRule {
    /// Who receives it.
    pub receiver: String,
    /// Its form.
    pub form: String,
    /// When it is due.
    pub due: Due,
}

/// A stored incident with what is not part of its answer.
pub(crate) struct Kept {
    pub(crate) incident: ConsentIncident,
    state: String,
    version: i64,
}

type Row = (String, Vec<u8>, Option<Vec<u8>>, String, i64, bool);

const CLASSES: [&str; 4] = ["I1", "I2", "I3", "I4"];

/// The class that was given; in doubt the highest (security §8.1).
fn class(given: Option<&kit_contract::Code>, old: &str) -> Result<String, Fault> {
    let class = given.map_or(old, kit_contract::Code::as_str).to_uppercase();
    CLASSES
        .contains(&class.as_str())
        .then_some(class)
        .ok_or(Fault::invalid("incidentClass"))
}

/// Staff with the permission and a written reason.
pub(crate) fn demanded<O: Declared>(admitted: &Admitted<O>) -> Result<(), Fault> {
    admitted.demand(&[Approval::Permission, Approval::Reason])?;
    staff(admitted)?;
    Ok(())
}

impl ConsentModule {
    pub(crate) fn opened_incident(&self, row: &Row) -> Result<Kept, Fault> {
        let (json, description, measures, state, version, _) = row;
        let mut value: serde_json::Value =
            serde_json::from_str(json).map_err(|_| Fault::Damaged("row"))?;
        let id = value.get("id").and_then(serde_json::Value::as_str);
        let id = id.ok_or(Fault::Damaged("row"))?.to_owned();
        let object = value.as_object_mut().ok_or(Fault::Damaged("row"))?;
        for (name, sealed) in [
            ("description", Some(description)),
            ("measures", measures.as_ref()),
        ] {
            if let Some(sealed) = sealed {
                let opened = self.secrets.open(&format!("{name}:{id}"), sealed)?;
                object.insert(name.to_owned(), opened.into());
            }
        }
        Ok(Kept {
            incident: read(&value.to_string())?,
            state: state.clone(),
            version: *version,
        })
    }

    async fn kept(&self, tx: &mut Tx<'_>, id: &str) -> Result<Kept, Fault> {
        let row = tx.optional::<Incident>((id,)).await?;
        self.opened_incident(&row.ok_or(ConsentError::RecordNotFound)?)
    }

    fn sealed(&self, name: &str, id: &str, value: &impl Wire) -> Result<Vec<u8>, Fault> {
        let value = text(value)?;
        self.secrets.seal(&format!("{name}:{id}"), &value)
    }

    /// Opens the notices of a class and sets the moments at which somebody looks again.
    async fn open_notices(
        &self,
        tx: &mut Tx<'_>,
        id: &str,
        found: Instant,
        rules: &[StepRule],
    ) -> Result<(), Fault> {
        let steps: Vec<serde_json::Value> = rules
            .iter()
            .map(|rule| {
                let (kind, count, at) = match rule.due {
                    Due::WithoutDelay => ("without_delay", None, None),
                    Due::Hours(n) => ("hours", Some(n), None),
                    Due::Months(n) => ("months", Some(n), None),
                    // An unknown calendar makes the notice due at once.
                    Due::BusinessDays(n) => match self.ports.business_due(found, n) {
                        Some(at) => ("at", None, Some(at.to_string())),
                        None => ("without_delay", None, None),
                    },
                };
                serde_json::json!({"receiver": rule.receiver, "form": rule.form, "kind": kind,
                    "count": count, "at": at})
            })
            .collect();
        let steps = serde_json::Value::from(steps).to_string();
        for (receiver, form, due) in tx.all::<OpenSteps>((id, &steps)).await? {
            let what = format!("step:{receiver}:{form}");
            self.watch(tx, id, &what, found, due).await?;
        }
        Ok(())
    }

    /// CNS-081: at half and at the end of the period of one notice.
    pub(crate) async fn watch(
        &self,
        tx: &mut Tx<'_>,
        id: &str,
        what: &str,
        found: Instant,
        due: At,
    ) -> Result<(), Fault> {
        let span = due.0.unix_millis().saturating_sub(found.unix_millis());
        let half = u64::try_from(span.checked_div(2).unwrap_or_default()).unwrap_or_default();
        let half = At(found).later(core::time::Duration::from_millis(half));
        for (point, at) in [("half", half), ("end", due)] {
            let key = format!("{id}:{what}:{point}");
            let content = format!("{id} {what} {point}");
            self.watch_notice(tx, key, &content, at).await?;
        }
        Ok(())
    }

    pub(crate) async fn record(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RecordIncident>,
        request: &RecordIncidentRequest,
    ) -> Result<RecordIncidentResponse, Fault> {
        demanded(admitted)?;
        let (once, first) = self.first_answer(tx, admitted, request).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let found = request.found_at;
        if found > self.clock.now() {
            return Err(Fault::invalid("foundAt"));
        }
        let class = class(request.incident_class.as_ref(), "I1")?;
        let row = RowId::new(ConsentId::new(&*self.clock, &*self.random).to_bytes());
        let id = uuid(row);
        let description = self.sealed("description", &id, &request.description)?;
        let measures = request.measures.as_ref();
        let measures = measures
            .map(|m| self.sealed("measures", &id, m))
            .transpose()?;
        let filter = self.filter(&id, &request.filter)?;
        let categories: Vec<String> = request
            .categories
            .iter()
            .map(|c| c.as_str().to_owned())
            .collect();
        let rules = self.ports.incident_steps(&class);
        let period = self.ports.settings().incident_notice_period;
        let persons = request.persons_count.and_then(|n| i64::try_from(n).ok());
        let params = (
            row,
            At(found),
            &*categories,
            persons,
            &*description,
            measures.as_deref(),
            &*class,
            filter.as_deref(),
            i64::try_from(period.as_millis()).unwrap_or(i64::MAX),
            rules.is_some(),
        );
        tx.run::<AddIncident>(params).await?;
        self.watch(tx, &id, "authority", found, At(found).later(period))
            .await?;
        self.open_notices(tx, &id, found, &rules.unwrap_or_default())
            .await?;
        let leader = request.leader_id.map(|leader| leader.to_string());
        let leader = leader.unwrap_or(staff(admitted)?.0);
        let of = (&*class, Some(&*leader));
        self.inform(tx, (&id, found), of, (&request.concerns, true))
            .await?;
        let answer = RecordIncidentResponse {
            incident: self.kept(tx, &id).await?.incident,
        };
        self.keep_answer(tx, &once, &answer).await?;
        Ok(answer)
    }

    fn filter(
        &self,
        id: &str,
        lines: &[crate::ConsentIncidentFilter],
    ) -> Result<Option<Vec<u8>>, Fault> {
        if lines.is_empty() {
            return Ok(None);
        }
        let written: Vec<serde_json::Value> = lines.iter().map(Wire::write).collect();
        let written = serde_json::Value::from(written).to_string();
        Ok(Some(self.secrets.seal(&format!("filter:{id}"), &written)?))
    }

    /// Records that notices have gone; one already recorded stays as it was.
    async fn record_sent(
        &self,
        tx: &mut Tx<'_>,
        id: &str,
        request: &UpdateIncidentRequest,
    ) -> Result<(), Fault> {
        // A handful of notices at most, each a row of its own.
        for sent in &request.sent {
            if sent.sent_at > self.clock.now() {
                return Err(Fault::invalid("sentAt"));
            }
            if sent.form.as_str() == NOTICE {
                let receipt = self.sealed("receipt", id, &sent.receipt)?;
                let receiver = sent.receiver.as_str();
                self.told(tx, &Told { id, receiver }, sent.sent_at, &receipt)
                    .await?;
                continue;
            }
            let key = (id, sent.receiver.as_str(), sent.form.as_str());
            if tx.optional::<StepSent>(key).await?.is_none() {
                return Err(Fault::invalid("sent"));
            }
            let receipt = self.sealed("receipt", id, &sent.receipt)?;
            let params = (key.0, key.1, key.2, At(sent.sent_at), &*receipt);
            tx.run::<SendStep>(params).await?;
        }
        Ok(())
    }

    pub(crate) async fn change(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::UpdateIncident>,
        request: &UpdateIncidentRequest,
    ) -> Result<UpdateIncidentResponse, Fault> {
        demanded(admitted)?;
        let (once, first) = self.first_answer(tx, admitted, request).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let id = request.incident_id.as_str();
        let row = row_of(id).ok_or(Fault::invalid("incidentId"))?;
        tx.lock::<LockIncident>(&[row]).await?;
        let old = self.kept(tx, id).await?;
        if request.etag.as_str() != old.version.to_string() {
            return Err(GeneralError::ChangedMeanwhile.into());
        }
        self.write_change(tx, &old, request).await?;
        let answer = UpdateIncidentResponse {
            incident: self.kept(tx, id).await?.incident,
        };
        self.keep_answer(tx, &once, &answer).await?;
        Ok(answer)
    }

    async fn write_change(
        &self,
        tx: &mut Tx<'_>,
        old: &Kept,
        request: &UpdateIncidentRequest,
    ) -> Result<(), Fault> {
        let id = request.incident_id.as_str();
        let state = word(&request.state, "CONSENT_INCIDENT_STATE_")?;
        let step = (old.state.as_str(), state.as_str());
        let drawn = matches!(
            step,
            ("open", "assessed") | ("assessed", "notified") | ("assessed" | "notified", "closed")
        );
        if old.state == "closed" || !(drawn || old.state == state) {
            return Err(ConsentError::IllegalStateChange.into());
        }
        let stored = tx.optional::<IncidentMeta>((id,)).await?;
        let (old_class, old_categories, _) = stored.ok_or(ConsentError::RecordNotFound)?;
        let class = class(request.incident_class.as_ref(), &old_class)?;
        let leader = request.leader_id.map(|leader| leader.to_string());
        let of = (&*class, leader.as_deref());
        let found = old.incident.found_at;
        self.inform(tx, (id, found), of, (&request.concerns, false))
            .await?;
        self.record_sent(tx, id, request).await?;
        let mut categories: Vec<String> = request
            .categories
            .iter()
            .map(|c| c.as_str().to_owned())
            .collect();
        if categories.is_empty() {
            categories = old_categories;
        }
        let rules = self.ports.incident_steps(&class);
        self.open_notices(
            tx,
            id,
            old.incident.found_at,
            rules.as_deref().unwrap_or_default(),
        )
        .await?;
        let notified = request
            .authority_notified_at
            .or(old.incident.authority_notified_at);
        let has_measures = request.measures.is_some() || old.incident.measures.is_some();
        let persons = request.persons_count.or(old.incident.persons_count);
        let complete = persons.is_some() && has_measures && !categories.is_empty();
        let open = tx.optional::<OpenStepCount>((id,)).await?;
        let allowed = match state.as_str() {
            "open" => true,
            "notified" => complete && notified.is_some(),
            "closed" => {
                complete
                    && open == Some((0,))
                    && rules.is_some()
                    && (notified.is_some() || request.no_notice_reason.is_some())
            }
            _ => complete,
        };
        if !allowed {
            return Err(ConsentError::IllegalStateChange.into());
        }
        let description = request.description.as_ref();
        let description = description
            .map(|d| self.sealed("description", id, d))
            .transpose()?;
        let measures = request.measures.as_ref();
        let measures = measures
            .map(|m| self.sealed("measures", id, m))
            .transpose()?;
        let reason = request.no_notice_reason.as_ref();
        let reason = reason.map(|r| self.sealed("noNotice", id, r)).transpose()?;
        let params = (
            id,
            &*state,
            &*categories,
            request.persons_count.and_then(|n| i64::try_from(n).ok()),
            description.as_deref(),
            measures.as_deref(),
            request.authority_notified_at.map(At),
            request
                .customer_text_id
                .as_ref()
                .map(kit_contract::Code::as_str),
            reason.as_deref(),
            &*class,
            rules.is_some(),
        );
        tx.run::<UpdateIncidentRow>(params).await?;
        if old.state == "open" && state == "assessed" {
            self.find_later(tx, id).await?;
        }
        Ok(())
    }
}

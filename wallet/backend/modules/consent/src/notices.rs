// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What goes on with an incident: alerts, the persons concerned and the lists.

use kit_contract::Admitted;
use kit_db::Context;
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;
use kit_jobs::Task;

use crate::fault::Fault;
use crate::give::word;
use crate::hold::staff;
use crate::incident::demanded;
use crate::informed::Told;
use crate::jobs::{alert, content};
use crate::module::{ConsentModule, cause};
use crate::ports::Outside;
use crate::queries::{
    Affected, CountAffected, Incident, IncidentMeta, ListIncidentRows, PutAffected, StepSent,
};
use crate::reads::{page, token};
use crate::{
    ConsentError, ConsentIncidentState, ListAffectedRequest, ListAffectedResponse,
    ListIncidentsRequest, ListIncidentsResponse, Storage, op,
};

impl ConsentModule {
    /// Alerts while a notice is not recorded (CNS-081).
    pub(crate) async fn incident_due(&self, ctx: &mut Context, task: &Task) -> Result<(), Fault> {
        let mut words = content(task)?.split(' ');
        let (Some(id), Some(what), Some(point)) = (words.next(), words.next(), words.next()) else {
            return Err(Fault::Damaged("job"));
        };
        self.boundaries.step_boundary(Boundary::new(
            "consent.notices",
            "incident_due 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause("consent.IncidentDue"), |tx| {
            Box::pin(async move {
                if let Some(receiver) = what.strip_prefix("receiver:") {
                    self.receiver_due(tx, &Told { id, receiver }, point, task)
                        .await?;
                    task.finish(tx, Storage).await?;
                    return Ok(());
                }
                let row = tx.optional::<Incident>((id,)).await?;
                let (.., notified) = row.ok_or(Fault::Damaged("incident"))?;
                let sent = match what.split_once(':') {
                    Some(("step", step)) => {
                        let (receiver, form) = step.split_once(':').ok_or(Fault::Damaged("job"))?;
                        let found = tx.optional::<StepSent>((id, receiver, form)).await?;
                        found == Some((true,))
                    }
                    _ => notified,
                };
                if !sent {
                    let kind = if point == "half" {
                        "incident_half"
                    } else {
                        "incident_due"
                    };
                    alert(tx, kind, task.key()).await?;
                }
                task.finish(tx, Storage).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// CNS-082: the persons that the filter finds, stored sealed.
    pub(crate) async fn find_affected(
        &self,
        ctx: &mut Context,
        task: &Task,
        outside: &dyn Outside,
    ) -> Result<bool, Fault> {
        let id = content(task)?;
        let stored = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<IncidentMeta>((id,)).await?) })
            })
            .await?;
        let (_, categories, filter) = stored.ok_or(Fault::Damaged("incident"))?;
        let filter = filter
            .map(|f| self.secrets.open(&format!("filter:{id}"), &f))
            .transpose()?;
        let filter = filter.unwrap_or_else(|| "[]".to_owned());
        let Some(mut found) = outside.find_affected(&categories, &filter).await else {
            return Ok(false);
        };
        found.sort_unstable_by_key(ToString::to_string);
        found.dedup();
        let count = i64::try_from(found.len()).unwrap_or(i64::MAX);
        let list: Vec<String> = found.iter().map(ToString::to_string).collect();
        let sealed = self
            .secrets
            .seal(&format!("affected:{id}"), &list.join(" "))?;
        self.boundaries.step_boundary(Boundary::new(
            "consent.notices",
            "find_affected 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause("consent.FindAffected"), |tx| {
            let sealed = &sealed;
            Box::pin(async move {
                if tx.run::<PutAffected>((id, sealed)).await? == 1 {
                    tx.run::<CountAffected>((id, count)).await?;
                }
                task.finish(tx, Storage).await?;
                Ok::<_, Fault>(true)
            })
        })
        .await
    }

    pub(crate) async fn affected(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListAffected>,
        request: &ListAffectedRequest,
    ) -> Result<ListAffectedResponse, Fault> {
        demanded(admitted)?;
        let id = request.incident_id.as_str();
        let (incident, sealed) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let incident = rx.optional::<IncidentMeta>((id,)).await?;
                    let sealed = rx.optional::<Affected>((id,)).await?;
                    Ok::<_, Fault>((incident.is_some(), sealed))
                })
            })
            .await?;
        if !incident {
            return Err(ConsentError::RecordNotFound.into());
        }
        // Not yet found is not the same as nobody.
        let (sealed,) = sealed.ok_or(GeneralError::DependencyUnavailable {
            after: core::time::Duration::from_secs(60),
        })?;
        let stored_list = self.secrets.open(&format!("affected:{id}"), &sealed)?;
        let after = request.page_token.as_ref().map(|t| t.as_str().to_owned());
        let (size, _) = page(request.page_size);
        let mut rest = stored_list
            .split(' ')
            .filter(|p| !p.is_empty() && after.as_deref().is_none_or(|a| *p > a));
        let found: Vec<&str> = rest.by_ref().take(size).collect();
        let last = found.last().filter(|_| rest.next().is_some());
        Ok(ListAffectedResponse {
            next_page_token: last.map(|p| token(p)).transpose()?,
            party_ids: found
                .iter()
                .map(|p| p.parse::<PartyId>().map_err(|_| Fault::Damaged("party")))
                .collect::<Result<_, _>>()?,
            as_of: self.clock.now(),
        })
    }

    pub(crate) async fn incidents(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListIncidents>,
        request: &ListIncidentsRequest,
    ) -> Result<ListIncidentsResponse, Fault> {
        staff(admitted)?;
        let state = request
            .state
            .map(|s: ConsentIncidentState| word(&s, "CONSENT_INCIDENT_STATE_"))
            .transpose()?;
        let after = request.page_token.as_ref().map(|t| t.as_str().to_owned());
        let (size, limit) = page(request.page_size);
        let rows = ctx
            .read_boxed(|rx| {
                let (state, after) = (&state, &after);
                Box::pin(async move {
                    let params = (state.as_deref(), after.as_deref(), limit);
                    Ok::<_, Fault>(rx.all::<ListIncidentRows>(params).await?)
                })
            })
            .await?;
        let incidents = rows
            .iter()
            .take(size)
            .map(|row| Ok(self.opened_incident(row)?.incident))
            .collect::<Result<Vec<_>, Fault>>()?;
        let last = incidents.last().filter(|_| rows.len() > size);
        Ok(ListIncidentsResponse {
            next_page_token: last.map(|i| token(i.id.as_str())).transpose()?,
            incidents,
            as_of: self.clock.now(),
        })
    }
}

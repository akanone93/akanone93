// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `onboarding.GetStanding`: whose an application is and where it stands, told to the module that
//! goes on with its kind and to no other (W-0037, `AGT-001`, `MER-001`, `BUS-001`).

use kit_contract::{Admitted, Module};
use kit_db::{Context, RowId};
use kit_errors::GeneralError;
use kit_ids::{ApplicationId, PartyId};
use serde_json::Value;

use crate::app::{App, Step, row};
use crate::fault::Fault;
use crate::module::OnboardingModule;
use crate::ports::Ports;
use crate::queries::ProvenPersons;
use crate::related::list;
use crate::{GetStandingRequest, GetStandingResponse, OnboardingKind, OnboardingStanding, op};

/// The kind of application that a module goes on with.
const fn kind_of(module: Module) -> Option<OnboardingKind> {
    match module {
        Module::Agents => Some(OnboardingKind::Agent),
        Module::Merchants => Some(OnboardingKind::Merchant),
        Module::Business => Some(OnboardingKind::Business),
        _ => None,
    }
}

impl<P: Ports> OnboardingModule<P> {
    pub(crate) async fn standing_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetStanding>,
        request: GetStandingRequest,
    ) -> Result<GetStandingResponse, Fault> {
        let asking = admitted.principal().calling_module();
        let kind = asking
            .and_then(kind_of)
            .ok_or(Fault::General(GeneralError::NotAllowed))?;
        let found = self.whole(ctx, request.application_id).await?;
        // An application of another kind and none at all are answered alike.
        let (app, _, steps) = found
            .filter(|(app, ..)| app.kind == kind)
            .ok_or(GeneralError::NotFound)?;
        let acting = app.acting.as_deref().map(party).transpose()?;
        let owner_ids = self.owners(ctx, &app, &steps).await?;
        let standing = OnboardingStanding {
            id: app.id,
            kind: app.kind,
            state: app.state,
            party_id: app.party,
            acting_party_id: acting,
            owner_ids,
        };
        Ok(GetStandingResponse { standing })
    }

    /// The persons whom the step `owners` names, each with its own finished application.
    async fn owners(
        &self,
        ctx: &mut Context,
        app: &App,
        steps: &[Step],
    ) -> Result<Vec<PartyId>, Fault> {
        let step = steps.iter().find(|step| step.code == "owners");
        let Some(data) = step.and_then(|step| step.data.as_deref()) else {
            return Ok(Vec::new());
        };
        let written = self
            .secrets
            .open_text(&format!("step:{}:owners", app.id), data)?;
        let value: Value = serde_json::from_str(&written).map_err(|_| Fault::Damaged("owners"))?;
        let ids = list(&value, "applicationIds").into_iter().map(|id| {
            let id = ApplicationId::parse(&id).map_err(|_| Fault::Damaged("owners"))?;
            Ok(row(id))
        });
        let ids: Vec<RowId> = ids.collect::<Result<_, Fault>>()?;
        let persons = ctx
            .read_boxed(|rx| {
                let ids = &ids;
                Box::pin(async move { Ok::<_, Fault>(rx.all::<ProvenPersons>((ids,)).await?) })
            })
            .await?;
        let mut owners = persons
            .iter()
            .map(|(id, _)| party(id))
            .collect::<Result<Vec<_>, _>>()?;
        owners.sort_unstable();
        owners.dedup();
        Ok(owners)
    }
}

fn party(text: &str) -> Result<PartyId, Fault> {
    PartyId::parse(text).map_err(|_| Fault::Damaged("party"))
}

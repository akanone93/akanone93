// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module and what its operations share.

use std::sync::Arc;

use kit_contract::shared::closure::{
    CloseRequest, CloseResponse, ClosureParticipant, ListObligationsRequest,
    ListObligationsResponse, op as closure,
};
use kit_contract::{Admitted, Caller, DbStore, Declared, Halt, NoError, Refusal, Wire};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_flow::Boundaries;
use kit_ids::{Clock, PartyId, Random};

use crate::{Company, Fault, Outside, Settings};

/// The module over its database. It keeps nothing in memory.
#[derive(Clone)]
pub struct MarketModule {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) settings: Arc<Settings>,
    pub(crate) outside: Arc<dyn Outside>,
    pub(crate) company: Arc<dyn Company>,
    pub(crate) boundaries: Boundaries,
    /// Of this running program only: the codes of `RequestScopes` are made with it.
    pub(crate) secret: Arc<str>,
}

impl MarketModule {
    /// The module with its settings and the others that it asks.
    ///
    /// # Errors
    /// The key of a setting that is out of its bounds.
    pub fn new(
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
        settings: Settings,
        outside: Arc<dyn Outside>,
        company: Arc<dyn Company>,
    ) -> Result<Self, &'static str> {
        settings.check()?;
        let mut secret = [0; 32];
        random.fill(&mut secret);
        let secret = secret.iter().map(|byte| format!("{byte:02x}"));
        Ok(Self {
            secret: secret.collect::<String>().into(),
            clock,
            random,
            settings: Arc::new(settings),
            outside,
            company,
            boundaries: Boundaries::default(),
        })
    }

    /// The same module, whose step boundaries a test watches.
    #[must_use]
    pub fn watched_by(mut self, boundaries: Boundaries) -> Self {
        self.boundaries = boundaries;
        self
    }

    /// The organisation for which a person acts and that person, if `business` says that the
    /// person holds the right there (`MKT-120`).
    pub(crate) async fn acting<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        right: &'static str,
    ) -> Result<(PartyId, PartyId), Fault> {
        let principal = admitted.principal();
        let whom = principal.acting_for().ok_or(Fault::not_allowed())?.whom();
        let organisation = PartyId::parse(&whom.to_string()).map_err(|_| Fault::not_allowed())?;
        let person = session_party(admitted)?;
        if !self.company.holds(organisation, person, right).await? {
            return Err(Fault::not_allowed());
        }
        Ok((organisation, person))
    }
}

impl core::fmt::Debug for MarketModule {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("MarketModule")
    }
}

/// The person who has signed in.
pub(crate) fn session_party<O: Declared>(admitted: &Admitted<O>) -> Result<PartyId, Fault> {
    let session = admitted.evidence().session();
    session
        .map(kit_contract::Session::party)
        .ok_or(Fault::General(GeneralError::NotAuthenticated))
}

pub(crate) fn is_staff<O: Declared>(admitted: &Admitted<O>) -> bool {
    admitted.principal().caller() == Caller::Staff
}

pub(crate) fn one_staff<O: Declared>(admitted: &Admitted<O>) -> Result<String, Fault> {
    let signed = admitted.evidence().signed().ok_or(Fault::not_allowed())?;
    Ok(signed.staff().to_string())
}

/// The two different persons of the staff who have signed.
pub(crate) fn two_staff<O: Declared>(admitted: &Admitted<O>) -> Result<(String, String), Fault> {
    let signed = admitted.evidence().signed().ok_or(Fault::not_allowed())?;
    let second = signed.second().filter(|second| *second != signed.staff());
    let second = second.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
    Ok((signed.staff().to_string(), second.to_string()))
}

/// The one column of the only row.
pub(crate) fn one_row(rows: Vec<(String,)>) -> Option<String> {
    rows.into_iter().next().map(|row| row.0)
}

/// An answer that this program has written, in the form of its type.
pub(crate) fn read_answer<A: Wire>(json: &str) -> Result<A, Fault> {
    let value = serde_json::from_str(json).map_err(|_| Fault::Damaged("answer"))?;
    A::accept(value).map_err(|_| Fault::Damaged("answer"))
}

impl ClosureParticipant for MarketModule {
    type Store = DbStore;

    async fn list_obligations(
        &self,
        ctx: &mut Context,
        _: &Admitted<closure::ListObligations>,
        request: ListObligationsRequest,
    ) -> Result<ListObligationsResponse, Refusal<NoError>> {
        let done = self.obligations(ctx, &request).await;
        done.map_err(|_| {
            GeneralError::DependencyUnavailable {
                after: core::time::Duration::from_secs(1),
            }
            .into()
        })
    }

    async fn close(
        &self,
        ctx: &mut Context,
        _: &Admitted<closure::Close>,
        request: CloseRequest,
    ) -> Result<CloseResponse, Halt<NoError>> {
        let done = self.end_person(ctx, &request).await;
        done.map_err(|_| {
            Refusal::from(GeneralError::DependencyUnavailable {
                after: core::time::Duration::from_secs(1),
            })
            .into()
        })
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module and what its operations share.

use std::sync::Arc;

use kit_contract::shared::closure::{
    CloseRequest, CloseResponse, ClosureParticipant, ListObligationsRequest,
    ListObligationsResponse, op as closure,
};
use kit_contract::{Admitted, Caller, DbStore, Declared, Halt, NoError, Refusal, Wire};
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use kit_flow::Boundaries;
use kit_ids::{Clock, CompanyAccountId, PartyId, Random};
use serde_json::Value;

use crate::access::Acting;
use crate::{Billing, BusinessEvent, Fault, Others, Secrets, Settings, UnjoinedBilling};
use crate::{Debits, FileWork, UnjoinedDebits, UnjoinedFiles};

/// The module over its database. It keeps nothing in memory.
#[derive(Clone)]
pub struct BusinessModule {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) settings: Settings,
    pub(crate) others: Arc<dyn Others>,
    pub(crate) boundaries: Boundaries,
    pub(crate) billing: Arc<dyn Billing>,
    pub(crate) keys: Option<Arc<Secrets>>,
    pub(crate) file_work: Arc<dyn FileWork>,
    pub(crate) debits: Arc<dyn Debits>,
}

impl BusinessModule {
    /// The module with its settings and the others that it asks.
    ///
    /// # Errors
    /// The key of a setting that is out of its bounds.
    pub fn new(
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
        settings: Settings,
        others: Arc<dyn Others>,
    ) -> Result<Self, &'static str> {
        settings.check()?;
        Ok(Self {
            clock,
            random,
            settings,
            others,
            boundaries: Boundaries::default(),
            billing: Arc::new(UnjoinedBilling),
            keys: None,
            file_work: Arc::new(UnjoinedFiles),
            debits: Arc::new(UnjoinedDebits),
        })
    }

    /// The same module with the others of invoices and collections and the keys that hide
    /// links and files. Without them these operations refuse.
    #[must_use]
    pub fn with_billing(mut self, billing: Arc<dyn Billing>, keys: Arc<Secrets>) -> Self {
        (self.billing, self.keys) = (billing, Some(keys));
        self
    }

    /// The same module with the others of payment files. Without them and the keys files
    /// are refused.
    #[must_use]
    pub fn with_files(mut self, files: Arc<dyn FileWork>, keys: Arc<Secrets>) -> Self {
        (self.file_work, self.keys) = (files, Some(keys));
        self
    }

    /// The same module with what direct debits need. Without it they are off.
    #[must_use]
    pub fn with_debits(mut self, debits: Arc<dyn Debits>) -> Self {
        self.debits = debits;
        self
    }

    /// The same module, whose step boundaries a test watches.
    #[must_use]
    pub fn watched_by(mut self, boundaries: Boundaries) -> Self {
        self.boundaries = boundaries;
        self
    }

    /// An ID that nothing else has, in the form of a UUID of version 4.
    pub(crate) fn new_uuid(&self) -> String {
        let mut bytes = [0_u8; 16];
        self.random.fill(&mut bytes);
        let number = u128::from_be_bytes(bytes) & !(0xF000_u128 << 64) & !(0xC0_u128 << 56);
        let hex = format!("{:032x}", number | (0x4000_u128 << 64) | (0x80_u128 << 56));
        let part = |from, to| hex.get(from..to).unwrap_or_default();
        format!(
            "{}-{}-{}-{}-{}",
            part(0, 8),
            part(8, 12),
            part(12, 16),
            part(16, 20),
            part(20, 32)
        )
    }
}

impl core::fmt::Debug for BusinessModule {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("BusinessModule")
    }
}

/// The person who has signed in.
pub(crate) fn session_party<O: Declared>(admitted: &Admitted<O>) -> Result<PartyId, Fault> {
    let session = admitted.evidence().session();
    session
        .map(kit_contract::Session::party)
        .ok_or(Fault::General(GeneralError::NotAuthenticated))
}

/// The signed-in person and the organisation for which the session acts. Nothing that a request
/// says chooses the company (BUS-004).
pub(crate) fn acting<O: Declared>(admitted: &Admitted<O>) -> Result<Acting, Fault> {
    let whom = admitted.principal().acting_for();
    let whom = whom.ok_or(Fault::not_allowed())?.whom().to_string();
    Ok(Acting {
        organisation: PartyId::parse(&whom).map_err(|_| Fault::not_allowed())?,
        person: session_party(admitted)?,
    })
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

/// An answer that this program or its database has written, in the form of its type.
pub(crate) fn read_answer<A: Wire>(json: &str) -> Result<A, Fault> {
    let value = serde_json::from_str(json).map_err(|_| Fault::Damaged("answer"))?;
    accept(value)
}

pub(crate) fn accept<A: Wire>(value: Value) -> Result<A, Fault> {
    A::accept(value).map_err(|_| Fault::Damaged("answer"))
}

/// A word of a result of a database function.
pub(crate) fn said<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

pub(crate) fn account_id(text: &str) -> Result<CompanyAccountId, Fault> {
    CompanyAccountId::parse(text).map_err(|_| Fault::Damaged("account"))
}

/// Writes an event in the transaction of its change.
/// What an event is about, where somebody made it.
#[derive(Clone, Copy)]
pub(crate) enum About<'a> {
    Company,
    Order(&'a str),
    Collection(&'a str),
    File(&'a str),
    Invoice(&'a str),
}

/// Who is told: the user who made it, or the administrators. A user who was removed is not.
pub(crate) async fn whom(
    tx: &mut Tx<'_>,
    account: &str,
    about: About<'_>,
) -> Result<Vec<PartyId>, Fault> {
    let (row, name) = match about {
        About::Company => (None, None),
        About::Order(id) | About::Collection(id) => (Some(id), None),
        About::File(id) | About::Invoice(id) => (None, Some(id)),
    };
    let told = tx.all::<crate::queries::Told>((account, row, name)).await?;
    let told = told.iter().map(|(party,)| PartyId::parse(party));
    told.collect::<Result<_, _>>()
        .map_err(|_| Fault::Damaged("user"))
}

pub(crate) async fn tell(
    tx: &mut Tx<'_>,
    account: &str,
    event: BusinessEvent,
) -> Result<(), Fault> {
    kit_events::write(tx, account, &event).await?;
    Ok(())
}

impl ClosureParticipant for BusinessModule {
    type Store = DbStore;

    async fn list_obligations(
        &self,
        ctx: &mut Context,
        _: &Admitted<closure::ListObligations>,
        request: ListObligationsRequest,
    ) -> Result<ListObligationsResponse, Refusal<NoError>> {
        let found = self.obligations_of(ctx, request).await;
        found.map_err(crate::fault::closing_refusal)
    }

    async fn close(
        &self,
        ctx: &mut Context,
        _: &Admitted<closure::Close>,
        request: CloseRequest,
    ) -> Result<CloseResponse, Halt<NoError>> {
        let done = self.close_company(ctx, request).await;
        done.map_err(|fault| crate::fault::closing_refusal(fault).into())
    }
}

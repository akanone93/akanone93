// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rows of the call log as the module reads them.

use kit_contract::Value;
use kit_db::{IdempotencyKey, RowId, Rx, Tx};
use kit_ids::Instant;

use crate::fault::Fault;
use crate::gate::{Permission, Work, permitted};
use crate::queries::{FindFacts, LockCall};
use crate::registry::OperationKind;
use crate::{ConnectorCallState as State, ConnectorError, ConnectorHealthState, ConnectorUse};

/// A column of a row that the database gave as JSON.
pub(crate) struct Json(Value);

impl Json {
    pub(crate) fn read(text: &str) -> Result<Self, Fault> {
        serde_json::from_str(text)
            .map(Self)
            .map_err(|_| Fault::Damaged)
    }

    pub(crate) fn optional(&self, name: &str) -> Option<String> {
        self.0.get(name).and_then(Value::as_str).map(str::to_owned)
    }

    pub(crate) fn text(&self, name: &str) -> Result<String, Fault> {
        self.optional(name).ok_or(Fault::Damaged)
    }

    pub(crate) fn number(&self, name: &str) -> Result<i64, Fault> {
        self.0
            .get(name)
            .and_then(Value::as_i64)
            .ok_or(Fault::Damaged)
    }

    pub(crate) fn instant(&self, name: &str) -> Option<Instant> {
        let millis = self.0.get(name).and_then(Value::as_i64)?;
        Instant::from_unix_millis(millis).ok()
    }

    pub(crate) fn flag(&self, name: &str) -> bool {
        self.0.get(name).and_then(Value::as_bool).unwrap_or(false)
    }

    pub(crate) fn value(&self, name: &str) -> Option<&Value> {
        self.0.get(name)
    }
}

/// The row of a UUID.
pub(crate) fn row(text: &str) -> Result<RowId, Fault> {
    let key = IdempotencyKey::parse(text).map_err(|_| Fault::invalid("request_key"))?;
    Ok(key.row())
}

pub(crate) fn uuid(id: RowId) -> String {
    IdempotencyKey::of_row(id).to_string()
}

/// One call, locked until the end of the transaction.
pub(crate) struct Call {
    pub(crate) id: RowId,
    pub(crate) state: State,
    pub(crate) json: Json,
}

pub(crate) async fn locked(tx: &mut Tx<'_>, id: RowId) -> Result<Option<Call>, Fault> {
    let Some(found) = tx.optional::<LockCall>((id,)).await? else {
        return Ok(None);
    };
    let json = Json::read(&found.0)?;
    let state = State::of(&json.text("state")?).ok_or(Fault::Damaged)?;
    Ok(Some(Call { id, state, json }))
}

/// What the registration and the health say about one operation.
pub(crate) struct Facts {
    pub(crate) r#use: ConnectorUse,
    pub(crate) health: ConnectorHealthState,
    pub(crate) kind: OperationKind,
    pub(crate) json: Json,
}

impl Facts {
    pub(crate) fn timeout_ms(&self) -> Result<u64, Fault> {
        u64::try_from(self.json.number("timeout_ms")?).map_err(|_| Fault::Damaged)
    }

    /// What this kind of work may do now.
    pub(crate) fn permits(&self, work: Work) -> Permission {
        let stopped = self.json.flag("stopped");
        let blocked = self.json.flag("blocked");
        permitted(work, (self.r#use, self.health), stopped, blocked)
    }

    /// Since when a breaker of the connector has been closed again.
    pub(crate) fn recovered(&self) -> Option<i64> {
        self.json.value("recovered")?.as_i64()
    }

    /// The largest amount in this currency; none if the currency is not covered.
    pub(crate) fn largest(&self, currency: &str) -> Option<u64> {
        self.json.value("amounts")?.get(currency)?.as_u64()
    }

    pub(crate) fn registered(&self, purpose: &str) -> bool {
        let purposes = self.json.value("purposes").and_then(Value::as_array);
        purposes.is_some_and(|list| list.iter().any(|p| p.as_str() == Some(purpose)))
    }
}

fn facts_of(text: &str) -> Result<Facts, Fault> {
    let json = Json::read(text)?;
    let kind = match json.optional("kind").as_deref() {
        Some("reading") => OperationKind::Reading,
        Some("effect") => OperationKind::Effect,
        Some("value") => OperationKind::Value,
        Some(_) => return Err(Fault::Damaged),
        None => return Err(ConnectorError::OperationNotSupported.into()),
    };
    Ok(Facts {
        r#use: ConnectorUse::of(&json.text("use")?).ok_or(Fault::Damaged)?,
        health: ConnectorHealthState::of(&json.text("state")?).ok_or(Fault::Damaged)?,
        kind,
        json,
    })
}

const UNKNOWN: Fault = Fault::Own(ConnectorError::ConnectorUnknown);

/// The facts within a transaction.
pub(crate) async fn facts(
    tx: &mut Tx<'_>,
    connector: &str,
    operation: &str,
) -> Result<Facts, Fault> {
    let found = tx.optional::<FindFacts>((connector, operation)).await?;
    facts_of(&found.ok_or(UNKNOWN)?.0)
}

/// The facts within a reading.
pub(crate) async fn read_facts(
    rx: &mut Rx<'_>,
    connector: &str,
    operation: &str,
) -> Result<Facts, Fault> {
    let found = rx.optional::<FindFacts>((connector, operation)).await?;
    facts_of(&found.ok_or(UNKNOWN)?.0)
}

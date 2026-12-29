// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What every operation uses: who asks, one answer for each key, values of the database.

use jiff::civil::Date;
use kit_contract::{Admitted, Declared, Wire};
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{CalendarDate, PartyId};
use serde::de::DeserializeOwned;

use crate::fault::Fault;
use crate::queries::{KeepAnswer, TakeKey};

/// The signed-in person. A person who acts for somebody else has no right here.
pub(crate) fn person<O: Declared>(admitted: &Admitted<O>) -> Result<PartyId, Fault> {
    let principal = admitted.principal();
    if principal.acting_for().is_some() {
        return Err(GeneralError::NotAllowed.into());
    }
    principal
        .party()
        .ok_or(Fault::General(GeneralError::NotAllowed))
}

/// A change that was asked for under a key.
pub(crate) struct Once {
    pub(crate) caller: String,
    pub(crate) operation: &'static str,
    pub(crate) key: RowId,
    pub(crate) content: String,
}

impl Once {
    pub(crate) fn of<O: Declared>(
        admitted: &Admitted<O>,
        request: &O::Request,
    ) -> Result<Self, Fault> {
        let principal = admitted.principal();
        let invalid = Fault::General(GeneralError::NotAllowed);
        let key = admitted.key().ok_or(invalid)?;
        let party = principal
            .party()
            .map_or_else(String::new, |p| p.to_string());
        Ok(Self {
            caller: format!("{}:{}:{party}", principal.caller().word(), principal.name()),
            operation: O::OPERATION.name,
            key: row(&key.to_string()).ok_or(Fault::Damaged)?,
            content: request.write().to_string(),
        })
    }

    /// The first answer of this key, or nothing where the change is still to be made. Until
    /// the transaction ends, nobody else can use the key.
    pub(crate) async fn first<A: Wire>(&self, tx: &mut Tx<'_>) -> Result<Option<A>, Fault> {
        let params = (&*self.caller, self.operation, self.key, &*self.content);
        let found = tx.optional::<TakeKey>(params).await?;
        let (outcome, answer) = found.ok_or(Fault::Damaged)?;
        match (outcome.as_str(), answer) {
            ("NEW", None) => Ok(None),
            ("SAME", Some(answer)) => {
                let value = serde_json::from_str(&answer).map_err(|_| Fault::Damaged)?;
                A::accept(value).map(Some).map_err(|_| Fault::Damaged)
            }
            ("KEY_REUSED", None) => Err(GeneralError::KeyReused.into()),
            _ => Err(Fault::Damaged),
        }
    }

    pub(crate) async fn keep(&self, tx: &mut Tx<'_>, answer: &impl Wire) -> Result<(), Fault> {
        let answer = answer.write().to_string();
        let params = (
            &*self.caller,
            self.operation,
            self.key,
            &*self.content,
            &*answer,
        );
        tx.optional::<KeepAnswer>(params).await?;
        Ok(())
    }

    /// The name of this request in a row that it creates.
    pub(crate) fn request_key(&self) -> String {
        let key = u128::from_be_bytes(*self.key.as_bytes());
        format!("{}|{}|{key:032x}", self.caller, self.operation)
    }
}

/// The bytes of a UUID in its usual text form.
pub(crate) fn row(uuid: &str) -> Option<RowId> {
    let digits: String = uuid.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&digits, 16).ok()?;
    (digits.len() == 32).then(|| RowId::new(number.to_be_bytes()))
}

/// An ID of the kit from a UUID that the database wrote.
macro_rules! id {
    ($kind:ty, $uuid:expr) => {
        crate::common::row($uuid)
            .and_then(|row| <$kind>::from_bytes(*row.as_bytes()).ok())
            .ok_or(crate::fault::Fault::Damaged)
    };
}
pub(crate) use id;

/// The row ID of an ID of the kit.
macro_rules! rid {
    ($id:expr) => {
        kit_db::RowId::new($id.to_bytes())
    };
}
pub(crate) use rid;

/// A row that the database wrote as JSON.
pub(crate) fn read_row<T: DeserializeOwned>(text: &str) -> Result<T, Fault> {
    serde_json::from_str(text).map_err(|_| Fault::Damaged)
}

pub(crate) fn date(text: &str) -> Result<Date, Fault> {
    text.parse().map_err(|_| Fault::Damaged)
}

pub(crate) fn calendar(date: Date) -> Result<CalendarDate, Fault> {
    CalendarDate::parse(&date.to_string()).map_err(|_| Fault::Damaged)
}

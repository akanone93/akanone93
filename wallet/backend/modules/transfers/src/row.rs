// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A row of the database as JSON, read with care.

use kit_money::{Currency, Money};
use serde_json::Value;

use crate::fault::Fault;

/// A row of the database as JSON.
pub(crate) struct Row(Value);

impl Row {
    pub(crate) fn read(text: &str) -> Result<Self, Fault> {
        serde_json::from_str(text)
            .map(Self)
            .map_err(|_| Fault::Damaged("row"))
    }

    pub(crate) fn text(&self, name: &'static str) -> Result<&str, Fault> {
        self.maybe(name).ok_or(Fault::Damaged(name))
    }

    pub(crate) fn maybe(&self, name: &str) -> Option<&str> {
        self.0.get(name).and_then(Value::as_str)
    }

    pub(crate) fn number(&self, name: &'static str) -> Result<i64, Fault> {
        let value = self.0.get(name).and_then(Value::as_i64);
        value.ok_or(Fault::Damaged(name))
    }

    pub(crate) fn small(&self, name: &'static str) -> Result<i32, Fault> {
        i32::try_from(self.number(name)?).map_err(|_| Fault::Damaged(name))
    }

    pub(crate) fn flag(&self, name: &str) -> bool {
        self.0.get(name).and_then(Value::as_bool).unwrap_or(false)
    }

    pub(crate) fn money(&self, name: &'static str) -> Result<Money, Fault> {
        let currency =
            Currency::parse(self.text("currency")?).map_err(|_| Fault::Damaged("currency"))?;
        Ok(Money::new(currency, self.number(name)?))
    }

    /// The rows of a list.
    pub(crate) fn list(&self, name: &'static str) -> Result<Vec<Self>, Fault> {
        let value = self.0.get(name).and_then(Value::as_array);
        let value = value.ok_or(Fault::Damaged(name))?;
        Ok(value.iter().cloned().map(Self).collect())
    }
}

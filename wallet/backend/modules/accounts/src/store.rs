// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Rows as the database gives them (one JSON text each), and keys of requests.

use kit_contract::{Admitted, Code, Declared, EntityRef, Wire};
use kit_db::{RowId, Tx};
use kit_ids::Instant;
use kit_money::{Currency, Money};
use serde_json::Value;

use crate::fault::Fault;
use crate::queries::{KeepAnswer, TakeKey};
use crate::seal::unhex;
use crate::{AccountEvent, AccountKind, AccountModule};

kit_events::published!(AccountEvent: source = "accounts", module = crate::Storage, subscribers = [
    "messages" => [
        "account.linked.v1",
        "account.unlinked.v1",
        "account.statementReady.v1",
        "account.miniStatementRequested.v1",
    ],
]);

/// One row.
pub(crate) struct Row(Value);

impl Row {
    pub(crate) fn read(text: &str) -> Result<Self, Fault> {
        serde_json::from_str(text)
            .map(Self)
            .map_err(|_| Fault::Damaged("row"))
    }

    pub(crate) fn all(texts: Vec<(String,)>) -> Result<Vec<Self>, Fault> {
        texts.into_iter().map(|(text,)| Self::read(&text)).collect()
    }

    /// The rows of a list.
    pub(crate) fn rows(self) -> Vec<Self> {
        match self.0 {
            Value::Array(rows) => rows.into_iter().map(Self).collect(),
            _ => Vec::new(),
        }
    }

    /// The first row of a list.
    pub(crate) fn first(&self) -> Option<Self> {
        self.0.get(0).cloned().map(Self)
    }

    pub(crate) fn opt(&self, name: &'static str) -> Option<&str> {
        self.0.get(name).and_then(Value::as_str)
    }

    pub(crate) fn text(&self, name: &'static str) -> Result<&str, Fault> {
        self.opt(name).ok_or(Fault::Damaged(name))
    }

    pub(crate) fn number(&self, name: &'static str) -> Option<i64> {
        self.0.get(name).and_then(Value::as_i64)
    }

    pub(crate) fn yes(&self, name: &'static str) -> bool {
        self.0.get(name).and_then(Value::as_bool).unwrap_or(false)
    }

    pub(crate) fn value(&self, name: &'static str) -> Option<&Value> {
        self.0.get(name).filter(|value| !value.is_null())
    }

    pub(crate) fn id(&self, name: &'static str) -> Result<RowId, Fault> {
        row_id(self.text(name)?).ok_or(Fault::Damaged(name))
    }

    pub(crate) fn instant(&self, name: &'static str) -> Option<Instant> {
        Instant::from_unix_millis(self.number(name)?).ok()
    }

    pub(crate) fn code(&self, name: &'static str) -> Option<Code> {
        Code::parse(self.opt(name)?).ok()
    }

    pub(crate) fn entity(&self, name: &'static str) -> Result<EntityRef, Fault> {
        EntityRef::parse(self.text(name)?).map_err(|_| Fault::Damaged(name))
    }

    pub(crate) fn currency(&self) -> Result<Currency, Fault> {
        Currency::parse(self.text("currency")?).map_err(|_| Fault::Damaged("currency"))
    }

    pub(crate) fn money(&self, name: &'static str) -> Result<Option<Money>, Fault> {
        let currency = self.currency()?;
        Ok(self.number(name).map(|minor| Money::new(currency, minor)))
    }

    /// A sealed column opened at its place.
    pub(crate) fn opened(
        &self,
        module: &AccountModule,
        name: &'static str,
        place: &str,
    ) -> Result<Option<String>, Fault> {
        let Some(sealed) = self.opt(name) else {
            return Ok(None);
        };
        module.keys.open(place, &unhex(sealed)?).map(Some)
    }

    pub(crate) fn kind(&self) -> Result<AccountKind, Fault> {
        Ok(match self.text("kind")? {
            "wallet" => AccountKind::Wallet,
            "bank_account" => AccountKind::BankAccount,
            "card" => AccountKind::Card,
            "loan" => AccountKind::Loan,
            "savings" => AccountKind::Savings,
            "group" => AccountKind::Group,
            _ => return Err(Fault::Damaged("kind")),
        })
    }
}

/// The bytes of a UUID in its usual text form.
pub(crate) fn row_id(uuid: &str) -> Option<RowId> {
    let digits: String = uuid.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&digits, 16).ok()?;
    (digits.len() == 32).then(|| RowId::new(number.to_be_bytes()))
}

/// A UUID in its usual text form.
pub(crate) fn uuid_text(bytes: [u8; 16]) -> String {
    let n = u128::from_be_bytes(bytes);
    let hex = format!("{n:032x}");
    let part = |from: usize, to: usize| hex.get(from..to).unwrap_or_default();
    format!(
        "{}-{}-{}-{}-{}",
        part(0, 8),
        part(8, 12),
        part(12, 16),
        part(16, 20),
        part(20, 32)
    )
}

/// A change asked for under a key.
pub(crate) struct Once {
    caller: String,
    operation: &'static str,
    key: RowId,
    content: String,
}

impl Once {
    pub(crate) fn of<O: Declared>(
        module: &AccountModule,
        admitted: &Admitted<O>,
        request: &O::Request,
    ) -> Result<Self, Fault> {
        let principal = admitted.principal();
        let key = admitted.key().ok_or(Fault::invalid("key"))?;
        let written = request.write().to_string();
        let caller = format!("{}:{}", principal.caller().word(), principal.name());
        // One person acting for two companies has two sets of keys.
        let caller = match principal.acting_for() {
            Some(other) => format!("{caller}:{}", other.whom()),
            None => caller,
        };
        Ok(Self {
            caller,
            operation: O::OPERATION.name,
            key: row_id(&key.to_string()).ok_or(Fault::invalid("key"))?,
            content: crate::seal::hex(&module.keys.hash("request", &[written.as_bytes()])),
        })
    }

    /// The first answer of this key, or nothing where the change is still to be made.
    pub(crate) async fn first<A: Wire>(
        &self,
        module: &AccountModule,
        tx: &mut Tx<'_>,
    ) -> Result<Option<A>, Fault> {
        let params = (&*self.caller, self.operation, self.key, &*self.content);
        let (outcome, answer) = tx
            .optional::<TakeKey>(params)
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        match (outcome.as_str(), answer) {
            ("NEW", None) => Ok(None),
            ("SAME", Some(sealed)) => {
                let text = module.keys.open(&self.content, &sealed)?;
                let value = serde_json::from_str(&text).map_err(|_| Fault::Damaged("answer"))?;
                A::accept(value)
                    .map(Some)
                    .map_err(|_| Fault::Damaged("answer"))
            }
            ("KEY_REUSED", None) => Err(Fault::General(kit_errors::GeneralError::KeyReused)),
            _ => Err(Fault::Damaged("outcome")),
        }
    }

    /// Keeps the answer, sealed, because it can hold a name or a number.
    pub(crate) async fn keep(
        &self,
        module: &AccountModule,
        tx: &mut Tx<'_>,
        answer: &impl Wire,
    ) -> Result<(), Fault> {
        let sealed = module
            .keys
            .seal(&self.content, &answer.write().to_string())?;
        let params = (
            &*self.caller,
            self.operation,
            self.key,
            &*self.content,
            &*sealed,
        );
        tx.run::<KeepAnswer>(params).await?;
        Ok(())
    }
}

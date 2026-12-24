// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the parts of the module share: why something is not done, the forms of values and
//! the keys of requests.

use core::fmt::Write as _;
use core::time::Duration;

use aws_lc_rs::digest;
use kit_class::Purpose;
use kit_contract::{Admitted, Code, Declared, PersonalText, Refusal, Wire};
use kit_db::{DbError, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{BusinessDate, Instant};

use crate::queries::{KeepAnswer, TakeKey};
use crate::{ReportError, Unavailable};

/// Why the module did not do something.
#[derive(Debug)]
pub enum Fault {
    /// The module refuses, with a code of its own.
    Refused(ReportError),
    /// The request is refused with a general code.
    General(GeneralError),
    /// The database did not do the work.
    Database(DbError),
    /// A port did not answer.
    Unavailable,
    /// A stored value does not have the form that this program writes.
    Damaged(&'static str),
}

impl From<ReportError> for Fault {
    fn from(error: ReportError) -> Self {
        Self::Refused(error)
    }
}

impl From<GeneralError> for Fault {
    fn from(error: GeneralError) -> Self {
        Self::General(error)
    }
}

impl From<DbError> for Fault {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

impl From<Unavailable> for Fault {
    fn from(_: Unavailable) -> Self {
        Self::Unavailable
    }
}

/// The wait that an answer proposes where something could not be reached.
pub(crate) fn later() -> GeneralError {
    GeneralError::DependencyUnavailable {
        after: Duration::from_secs(1),
    }
}

pub(crate) fn refusal(fault: Fault) -> Refusal<ReportError> {
    match fault {
        Fault::Refused(error) => error.into(),
        Fault::General(error) => error.into(),
        // Nothing is known about the reason, and nothing was made final.
        Fault::Database(_) | Fault::Unavailable => later().into(),
        Fault::Damaged(_) => GeneralError::StoppedForSafety.into(),
    }
}

pub(crate) fn invalid(field: &'static str) -> Fault {
    Fault::General(GeneralError::InvalidRequest { field })
}

/// Titles and reasons are read to be sealed.
pub(crate) struct Keeping;

impl Purpose for Keeping {
    fn name(&self) -> &'static str {
        "report_record"
    }
}

pub(crate) fn reveal(text: &PersonalText) -> &str {
    text.reveal_for(&Keeping)
}

pub(crate) fn sha256(bytes: &[u8]) -> Vec<u8> {
    digest::digest(&digest::SHA256, bytes).as_ref().to_vec()
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    let mut text = String::new();
    for byte in bytes {
        // Writing into a text cannot fail.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

pub(crate) fn unhex(text: &str) -> Result<Vec<u8>, Fault> {
    let digit = |b: u8| char::from(b).to_digit(16);
    let pairs = text.as_bytes().chunks(2).map(|pair| match pair {
        [high, low] => {
            let value = digit(*high)?.checked_mul(16)?.checked_add(digit(*low)?)?;
            u8::try_from(value).ok()
        }
        _ => None,
    });
    pairs
        .collect::<Option<Vec<u8>>>()
        .ok_or(Fault::Damaged("hex"))
}

/// The key of a row from a UUID in its usual text form.
pub(crate) fn row_of(uuid: &str) -> Result<RowId, Fault> {
    let digits: String = uuid.chars().filter(|c| *c != '-').collect();
    let bytes = unhex(&digits)?;
    let bytes: [u8; 16] = bytes.try_into().map_err(|_| Fault::Damaged("id"))?;
    Ok(RowId::new(bytes))
}

/// The text form of the key of a row.
pub(crate) fn uuid_of(row: RowId) -> String {
    let mut text = hex(row.as_bytes());
    for place in [20, 16, 12, 8] {
        text.insert(place, '-');
    }
    text
}

pub(crate) fn instant(millis: i64) -> Result<Instant, Fault> {
    Instant::from_unix_millis(millis).map_err(|_| Fault::Damaged("time"))
}

pub(crate) fn date(text: &str) -> Result<BusinessDate, Fault> {
    BusinessDate::parse(text).map_err(|_| Fault::Damaged("date"))
}

pub(crate) fn code(text: &str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| Fault::Damaged("code"))
}

/// A change that was asked for under a key: either it was made before, or it may be made.
pub(crate) struct Once {
    caller: String,
    operation: String,
    key: RowId,
    content: Vec<u8>,
}

/// What a key already stands for.
pub(crate) enum Seen {
    New,
    Before(Option<String>),
}

impl Once {
    /// `part` separates the calls of one key that belong to one answer in several parts.
    pub(crate) fn of<O: Declared>(
        admitted: &Admitted<O>,
        request: &O::Request,
        part: u32,
    ) -> Result<Self, Fault> {
        let principal = admitted.principal();
        let key = admitted.key().ok_or(invalid("idempotency_key"))?;
        Ok(Self {
            caller: format!("{}:{}", principal.caller().word(), principal.name()),
            operation: format!("{}/{part}", O::OPERATION.name),
            key: row_of(&key.to_string())?,
            content: sha256(request.write().to_string().as_bytes()),
        })
    }

    /// Takes the key until the transaction ends.
    pub(crate) async fn take(&self, tx: &mut Tx<'_>) -> Result<Seen, Fault> {
        let params = (&*self.caller, &*self.operation, self.key, &self.content);
        let (new, same, answer) = tx
            .optional::<TakeKey>(params)
            .await?
            .ok_or(Fault::Damaged("key"))?;
        match (new, same) {
            (true, _) => Ok(Seen::New),
            (false, true) => Ok(Seen::Before(answer)),
            (false, false) => Err(GeneralError::KeyReused.into()),
        }
    }

    pub(crate) async fn keep(&self, tx: &mut Tx<'_>, answer: &impl Wire) -> Result<(), Fault> {
        let answer = answer.write().to_string();
        let params = (&*self.caller, &*self.operation, self.key, &*answer);
        tx.run::<KeepAnswer>(params).await?;
        Ok(())
    }
}

/// The first answer that was kept for a key.
pub(crate) fn first<A: Wire>(answer: Option<String>) -> Result<A, Fault> {
    let answer = answer.ok_or(Fault::Damaged("answer"))?;
    let value = serde_json::from_str(&answer).map_err(|_| Fault::Damaged("answer"))?;
    A::accept(value).map_err(|_| Fault::Damaged("answer"))
}

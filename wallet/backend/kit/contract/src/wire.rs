// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reading and writing of messages in the JSON form of Protocol Buffers.

use kit_errors::codes::general::General;
use kit_errors::{Failure, Value as Shown};
use kit_money::{Currency, Money, Ppm, Rate};
use serde_json::{Map, Value};

/// The members of a JSON object.
pub type Object = Map<String, Value>;

/// The longest list that is read. Lists of an answer hold at most 100 entries; a journal may
/// have 1,000 lines.
pub const MAX_ITEMS: usize = 1000;

/// The rule that a field breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// The field is needed and absent.
    Missing,
    /// The message has a field that its definition does not name.
    Unknown,
    /// The value does not have the form of its type.
    Form,
}

/// Why a message is refused: the field and the rule, never the content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Misfit {
    /// Name of the field; for an unknown field the name of the message.
    pub field: &'static str,
    /// The rule that is broken.
    pub rule: Rule,
}

impl From<Misfit> for Failure {
    /// `WLT-0002` with the name of the field.
    fn from(misfit: Misfit) -> Self {
        Self::new(General::INVALID_REQUEST).with_value("field", Shown::Term(misfit.field))
    }
}

/// A type with one JSON form. Reading refuses every other form.
pub trait Wire: Sized {
    /// Reads a value.
    ///
    /// # Errors
    /// The rule that the value breaks; the caller names the field.
    fn read(value: Value) -> Result<Self, Misfit>;

    /// Writes the value in the form that `read` takes.
    fn write(&self) -> Value;

    /// What an absent field stands for; nothing where the field is needed.
    #[must_use]
    fn absent() -> Option<Self> {
        None
    }

    /// Whether the field is left out when the message is written.
    fn is_absent(&self) -> bool {
        false
    }

    /// The form in which an error can show this value; nothing for a type without one.
    fn shown(&self) -> Option<Shown> {
        None
    }
}

/// A value that breaks the form of its type. The field is filled in by [`Fields::take`].
pub(crate) const MALFORMED: Misfit = Misfit {
    field: "",
    rule: Rule::Form,
};

/// The JSON name of a field: `account_id` becomes `accountId`.
fn json_name(field: &str) -> String {
    let mut name = String::with_capacity(field.len());
    let mut capital = false;
    for letter in field.trim_start_matches("r#").chars() {
        if letter == '_' {
            capital = true;
        } else if capital {
            name.extend(letter.to_uppercase());
            capital = false;
        } else {
            name.push(letter);
        }
    }
    name
}

/// The fields of a message that is being read.
pub struct Fields {
    message: &'static str,
    object: Object,
}

impl Fields {
    /// Opens a message.
    ///
    /// # Errors
    /// `Form` for anything but an object.
    pub fn open(message: &'static str, value: Value) -> Result<Self, Misfit> {
        match value {
            Value::Object(object) => Ok(Self { message, object }),
            _ => Err(MALFORMED),
        }
    }

    /// Takes one field out.
    ///
    /// # Errors
    /// `Missing` for a needed field, or the rule that its value breaks.
    pub fn take<T: Wire>(&mut self, field: &'static str) -> Result<T, Misfit> {
        let Some(value) = self.object.remove(&json_name(field)) else {
            let rule = Rule::Missing;
            return T::absent().ok_or(Misfit { field, rule });
        };
        T::read(value).map_err(|inner| Misfit {
            field: if inner.field.is_empty() {
                field
            } else {
                inner.field
            },
            rule: inner.rule,
        })
    }

    /// Takes the only field of a choice.
    ///
    /// # Errors
    /// `Missing` without a field, `Form` for several.
    pub fn choice(self) -> Result<(String, Value), Misfit> {
        let field = self.message;
        let mut members = self.object.into_iter();
        let first = members.next().ok_or(Misfit {
            field,
            rule: Rule::Missing,
        })?;
        match members.next() {
            None => Ok(first),
            Some(_) => Err(Misfit {
                field,
                rule: Rule::Form,
            }),
        }
    }

    /// Ends the reading.
    ///
    /// # Errors
    /// `Unknown` if a field is left that nobody has asked for.
    pub fn close(self) -> Result<(), Misfit> {
        if self.object.is_empty() {
            return Ok(());
        }
        Err(Misfit {
            field: self.message,
            rule: Rule::Unknown,
        })
    }
}

/// The fields of a message that is being written.
#[derive(Default)]
pub struct Writer(Object);

impl Writer {
    /// Adds one field, unless its value stands for an absent one.
    #[must_use]
    pub fn put<T: Wire>(mut self, field: &'static str, value: &T) -> Self {
        if !value.is_absent() {
            self.0.insert(json_name(field), value.write());
        }
        self
    }

    /// The finished message.
    #[must_use]
    pub fn close(self) -> Value {
        Value::Object(self.0)
    }
}

/// Whether the JSON name of a choice belongs to this field.
#[doc(hidden)]
#[must_use]
pub fn is_field(name: &str, field: &str) -> bool {
    name == json_name(field)
}

/// A message with only this field, written also when its value stands for an absent one.
#[doc(hidden)]
#[must_use]
pub fn chosen<T: Wire>(field: &str, value: &T) -> Value {
    Value::Object(Object::from_iter([(json_name(field), value.write())]))
}

impl<T: Wire> Wire for Option<T> {
    fn read(value: Value) -> Result<Self, Misfit> {
        T::read(value).map(Some)
    }

    fn write(&self) -> Value {
        self.as_ref().map_or(Value::Null, T::write)
    }

    fn absent() -> Option<Self> {
        Some(None)
    }

    fn is_absent(&self) -> bool {
        self.is_none()
    }

    fn shown(&self) -> Option<Shown> {
        self.as_ref().and_then(T::shown)
    }
}

impl<T: Wire> Wire for Vec<T> {
    fn read(value: Value) -> Result<Self, Misfit> {
        match value {
            Value::Array(items) if items.len() <= MAX_ITEMS => {
                items.into_iter().map(T::read).collect()
            }
            _ => Err(MALFORMED),
        }
    }

    fn write(&self) -> Value {
        self.iter().map(T::write).collect()
    }

    fn absent() -> Option<Self> {
        Some(Self::new())
    }

    fn is_absent(&self) -> bool {
        self.is_empty()
    }
}

impl Wire for bool {
    fn read(value: Value) -> Result<Self, Misfit> {
        value.as_bool().ok_or(MALFORMED)
    }

    fn write(&self) -> Value {
        Value::Bool(*self)
    }

    fn absent() -> Option<Self> {
        Some(false)
    }

    fn is_absent(&self) -> bool {
        !self
    }
}

macro_rules! small_numbers {
    ($($kind:ty)+) => {$(
        impl Wire for $kind {
            fn read(value: Value) -> Result<Self, Misfit> {
                let number = value.as_i64().ok_or(MALFORMED)?;
                Self::try_from(number).map_err(|_| MALFORMED)
            }

            fn write(&self) -> Value {
                Value::from(*self)
            }

            fn absent() -> Option<Self> {
                Some(0)
            }

            fn is_absent(&self) -> bool {
                *self == 0
            }

            fn shown(&self) -> Option<Shown> {
                Some(Shown::Count(i64::from(*self)))
            }
        }
    )+};
}

small_numbers! { i32 u32 }

/// 64-bit numbers are carried as text, written without a sign or zeros in front.
macro_rules! large_numbers {
    ($($kind:ty)+) => {$(
        impl Wire for $kind {
            fn read(value: Value) -> Result<Self, Misfit> {
                let text = value.as_str().ok_or(MALFORMED)?;
                let number: Self = text.parse().map_err(|_| MALFORMED)?;
                if number.to_string() == text { Ok(number) } else { Err(MALFORMED) }
            }

            fn write(&self) -> Value {
                Value::String(self.to_string())
            }

            fn absent() -> Option<Self> {
                Some(0)
            }

            fn is_absent(&self) -> bool {
                *self == 0
            }

            fn shown(&self) -> Option<Shown> {
                i64::try_from(*self).ok().map(Shown::Count)
            }
        }
    )+};
}

large_numbers! { i64 u64 }

/// Types whose JSON form is the one text that they parse and display.
macro_rules! texts {
    ($($kind:ty)+) => {$(
        impl Wire for $kind {
            fn read(value: Value) -> Result<Self, Misfit> {
                let text = value.as_str().ok_or(MALFORMED)?;
                <$kind>::parse(text).map_err(|_| MALFORMED)
            }

            fn write(&self) -> Value {
                Value::String(self.to_string())
            }
        }
    )+};
}

pub(crate) use texts;

texts! { kit_ids::BusinessDate kit_ids::CalendarDate kit_ids::MovementReference }

impl Wire for Currency {
    fn read(value: Value) -> Result<Self, Misfit> {
        let code = value.as_str().ok_or(MALFORMED)?;
        Self::parse(code)
            .or_else(|_| Self::parse_points(code))
            .map_err(|_| MALFORMED)
    }

    fn write(&self) -> Value {
        Value::from(self.code())
    }
}

impl Wire for Money {
    fn read(value: Value) -> Result<Self, Misfit> {
        let mut fields = Fields::open("Money", value)?;
        let currency = fields.take("currency_code")?;
        let minor_units = fields.take("minor_units")?;
        fields.close()?;
        Ok(Self::new(currency, minor_units))
    }

    fn write(&self) -> Value {
        Writer::default()
            .put("currency_code", &self.currency())
            .put("minor_units", &self.minor_units())
            .close()
    }

    fn shown(&self) -> Option<Shown> {
        let letters = <[u8; 3]>::try_from(self.currency().code().as_bytes()).ok()?;
        Some(Shown::Money {
            minor: self.minor_units(),
            currency: kit_errors::Currency::new(letters)?,
        })
    }
}

impl Wire for Ppm {
    fn read(value: Value) -> Result<Self, Misfit> {
        let mut fields = Fields::open("Ppm", value)?;
        let parts = fields.take("value")?;
        fields.close()?;
        Self::new(parts).map_err(|_| MALFORMED)
    }

    fn write(&self) -> Value {
        Writer::default().put("value", &self.parts()).close()
    }
}

impl Wire for Rate {
    fn read(value: Value) -> Result<Self, Misfit> {
        let mut fields = Fields::open("Rate", value)?;
        let base = fields.take("base")?;
        let quote = fields.take("quote")?;
        let text: crate::Decimal = fields.take("value")?;
        let end: kit_ids::Instant = fields.take("valid_until")?;
        fields.close()?;
        Self::parse(base, quote, text.as_str(), end.unix_millis()).map_err(|_| MALFORMED)
    }

    /// An end beyond the calendar cannot be written and is left out, so that nobody reads it.
    fn write(&self) -> Value {
        let end = kit_ids::Instant::from_unix_millis(self.valid_until_unix_ms()).ok();
        let writer = Writer::default()
            .put("base", &self.base())
            .put("quote", &self.quote())
            .put("valid_until", &end);
        let mut value = writer.close();
        if let Value::Object(object) = &mut value {
            object.insert("value".to_owned(), Value::String(self.value_text()));
        }
        value
    }
}

impl Wire for kit_ids::Instant {
    fn read(value: Value) -> Result<Self, Misfit> {
        let text = value.as_str().ok_or(MALFORMED)?;
        Self::parse(text).map_err(|_| MALFORMED)
    }

    fn write(&self) -> Value {
        Value::String(self.to_string())
    }

    fn shown(&self) -> Option<Shown> {
        Some(Shown::Time(self.unix_millis().div_euclid(1000)))
    }
}

/// Gives every entity ID its JSON form and lists prefix and name for the generator.
macro_rules! entity_ids {
    ($($name:ident)+) => {
        texts! { $(kit_ids::$name)+ }

        /// Prefix and type of every entity ID.
        pub const ENTITY_IDS: &[(&str, &str)] = &[$((kit_ids::$name::PREFIX, stringify!($name))),+];

        /// Whether a text is an ID of any entity.
        pub(crate) fn is_entity_id(text: &str) -> bool {
            $(kit_ids::$name::parse(text).is_ok())||+
        }
    };
}

entity_ids! {
    InstitutionId PartyId RelationId DeviceId SessionId CredentialId ApprovalId ConsentId
    ApplicationId VerificationId LedgerAccountId JournalId HoldId WalletId BankAccountId
    MovementId QuoteId ScheduleId PayeeId PaymentRequestId BillerId SavedBillerId CardId LoanId
    SavingsId SavingsGroupId OutletId MerchantId ShopId TillId QrCodeId PaymentLinkId
    CompanyAccountId BulkFileId InvoiceId PartnerId MiniAppId OfferId MessageId CaseId
    ComplaintId DisputeId SettlementBatchId ReconciliationRunId ReconciliationExceptionId
    ConfigVersionId EventId AuditEntryId ReportId MigrationRunId OutsideAccountId PrivateTextId
    ConversationId ServiceNoticeId CellId StaffId StaffChangeId MandateId InstructionId PermitId
    CauseId StopOrderId FindingId FraudReportId
}

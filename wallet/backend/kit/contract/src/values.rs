// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The JSON form of numbers, amounts, times and IDs.

use kit_money::{Currency, Money, Ppm, Rate};
use serde_json::Value;

use crate::wire::MALFORMED;
use crate::{Fields, Misfit, Reading, Wire, Writer};

impl Wire for bool {
    fn decode(value: Value, _: Reading) -> Result<Self, Misfit> {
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
            fn decode(value: Value, _: Reading) -> Result<Self, Misfit> {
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
        }
    )+};
}

small_numbers! { i32 u32 }

/// 64-bit numbers are carried as text, written without a sign or zeros in front.
macro_rules! large_numbers {
    ($($kind:ty)+) => {$(
        impl Wire for $kind {
            fn decode(value: Value, _: Reading) -> Result<Self, Misfit> {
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
        }
    )+};
}

large_numbers! { i64 u64 }

/// Types whose JSON form is the one text that they parse and display.
macro_rules! texts {
    ($($kind:ty)+) => {$(
        impl Wire for $kind {
            fn decode(value: Value, _: Reading) -> Result<Self, Misfit> {
                let text = value.as_str().ok_or(MALFORMED)?;
                <$kind>::parse(text).map_err(|_| MALFORMED)
            }

            fn write(&self) -> Value {
                Value::String(self.to_string())
            }
        }
    )+};
}

texts! { kit_ids::BusinessDate kit_ids::CalendarDate kit_ids::MovementReference }

impl Wire for Currency {
    fn decode(value: Value, _: Reading) -> Result<Self, Misfit> {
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
    fn decode(value: Value, reading: Reading) -> Result<Self, Misfit> {
        let mut fields = Fields::open("Money", value, reading)?;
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
}

impl Wire for Ppm {
    fn decode(value: Value, reading: Reading) -> Result<Self, Misfit> {
        let mut fields = Fields::open("Ppm", value, reading)?;
        let parts = fields.take("value")?;
        fields.close()?;
        Self::new(parts).map_err(|_| MALFORMED)
    }

    fn write(&self) -> Value {
        Writer::default().put("value", &self.parts()).close()
    }
}

impl Wire for Rate {
    fn decode(value: Value, reading: Reading) -> Result<Self, Misfit> {
        let mut fields = Fields::open("Rate", value, reading)?;
        let base = fields.take("base")?;
        let quote = fields.take("quote")?;
        let text: crate::Decimal = fields.take("value")?;
        let end = fields.take("valid_until")?;
        fields.close()?;
        Self::parse(base, quote, text.as_str(), end).map_err(|_| MALFORMED)
    }

    fn write(&self) -> Value {
        let writer = Writer::default()
            .put("base", &self.base())
            .put("quote", &self.quote())
            .put("valid_until", &self.valid_until());
        let mut value = writer.close();
        if let Value::Object(object) = &mut value {
            object.insert("value".to_owned(), Value::String(self.value_text()));
        }
        value
    }
}

impl Wire for kit_ids::Instant {
    fn decode(value: Value, _: Reading) -> Result<Self, Misfit> {
        let text = value.as_str().ok_or(MALFORMED)?;
        Self::parse(text).map_err(|_| MALFORMED)
    }

    fn write(&self) -> Value {
        Value::String(self.to_string())
    }
}

/// Several names of the register of errors; every other text is refused.
impl Wire for kit_errors::Names {
    fn decode(value: Value, _: Reading) -> Result<Self, Misfit> {
        let Value::Array(names) = value else {
            return Err(MALFORMED);
        };
        let read = |list: Self, name: &Value| {
            let more = list.with(name.as_str()?)?;
            (more != list).then_some(more)
        };
        names.iter().try_fold(Self::NONE, read).ok_or(MALFORMED)
    }

    fn write(&self) -> Value {
        self.iter().collect()
    }

    fn absent() -> Option<Self> {
        Some(Self::NONE)
    }

    fn is_absent(&self) -> bool {
        self.is_empty()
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
    CauseId StopOrderId FindingId FraudReportId StaffKeyListId ContainerId
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What ends an operation early, and how the caller sees it.

use kit_contract::{Refusal, Refused};
use kit_db::DbError;
use kit_errors::GeneralError;

use crate::{MerchantError, Unanswered};

/// When a request without an answer may be repeated.
const AGAIN: core::time::Duration = core::time::Duration::from_secs(5);

mod below {
    use kit_errors::codes::movement::Movement as Codes;

    kit_contract::module_errors! {
        /// The one refusal of `movement` that this module finds first (MER-060).
        pub enum Below(Codes) {
            /// More than was paid.
            RefundExceedsPayment = REFUND_EXCEEDS_PAYMENT, FailedPrecondition, No;
        }
    }
}

#[derive(Debug)]
pub(crate) enum Fault {
    Own(MerchantError),
    General(GeneralError),
    TooMuchBack,
    /// The number of a new till is taken; another one is drawn.
    Taken,
    /// A suspension is lifted by two persons.
    Pair,
}

/// A refusal of the database carries its own code; every other error is an outage.
impl From<DbError> for Fault {
    fn from(error: DbError) -> Self {
        match error {
            DbError::Unexpected { code } => named(&code),
            DbError::NotAllowed => DAMAGED,
            _ => Self::General(GeneralError::DependencyUnavailable { after: AGAIN }),
        }
    }
}

fn named(code: &str) -> Fault {
    let field = |field| Fault::General(GeneralError::InvalidRequest { field });
    Fault::Own(match code {
        "M2100" => MerchantError::MerchantExists,
        "M2101" => MerchantError::CategoryForbidden,
        "M2102" => MerchantError::StructureLimit,
        "M2103" => MerchantError::ShiftRequired,
        "M2104" => MerchantError::NameNotAllowed,
        "M2105" => MerchantError::MerchantNotAvailable,
        "M2106" => MerchantError::CodeNotPayable,
        "M2107" => MerchantError::RefundNotPermitted,
        "M2108" => MerchantError::RefundTooLate,
        "M2109" => MerchantError::RefundNotFunded,
        "M2110" => MerchantError::DisputeDeadlinePassed,
        "M2111" => MerchantError::MerchantRestricted,
        "M2112" => MerchantError::ObligationsOpen,
        "M2113" => MerchantError::OrderConflict,
        "M2114" => MerchantError::PartnerRequestRefused,
        "M2115" => MerchantError::AmountNotAllowed,
        "M1117" => return Fault::TooMuchBack,
        "MTAKE" => return Fault::Taken,
        "MPAIR" => return Fault::Pair,
        "MNONE" => return NOT_FOUND,
        "MDENY" => return Fault::General(GeneralError::NotAllowed),
        "MCHNG" => return Fault::General(GeneralError::ChangedMeanwhile),
        "MREUS" => return Fault::General(GeneralError::KeyReused),
        "MRATE" => {
            let after = core::time::Duration::from_secs(60);
            return Fault::General(GeneralError::TooManyRequests { after });
        }
        "MF001" => return field("amount"),
        "MF002" => return field("kind"),
        "MF003" => return field("version"),
        "MF004" => return field("evidence"),
        "MF005" => return field("category"),
        "MF006" => return field("shopId"),
        "MF007" => return field("deviceId"),
        "MF008" => return field("rights"),
        "MF009" => return field("partyId"),
        "MF010" => return field("invoiceRef"),
        "MF011" => return field("uses"),
        "MF012" => return field("linkId"),
        "MF013" => return field("items"),
        "MF014" => return field("publicKey"),
        "MF015" => return field("events"),
        "MF016" => return field("returnAddress"),
        "MF017" => return field("toDate"),
        "MF018" => return field("merchantId"),
        // A value of the request that no column takes. Nothing was changed.
        _ => return DAMAGED,
    })
}

impl From<MerchantError> for Fault {
    fn from(error: MerchantError) -> Self {
        Self::Own(error)
    }
}

impl From<GeneralError> for Fault {
    fn from(error: GeneralError) -> Self {
        Self::General(error)
    }
}

/// A question without an answer ends the operation; nothing is taken as a yes.
impl From<Unanswered> for Fault {
    fn from(_: Unanswered) -> Self {
        Self::General(GeneralError::DependencyUnavailable { after: AGAIN })
    }
}

impl From<Fault> for Refusal<MerchantError> {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Own(error) => Self::from(error),
            Fault::General(error) => Self::from(error),
            Fault::TooMuchBack => Self::Passed(Refused::of(below::Below::RefundExceedsPayment)),
            Fault::Taken => Self::from(GeneralError::DependencyUnavailable { after: AGAIN }),
            Fault::Pair => Self::from(GeneralError::ApprovalRequired),
        }
    }
}

/// A stored or answered value that cannot be.
pub(crate) const DAMAGED: Fault = Fault::General(GeneralError::StoppedForSafety);
/// The object does not exist, or the caller may not know that it does.
pub(crate) const NOT_FOUND: Fault = Fault::General(GeneralError::NotFound);

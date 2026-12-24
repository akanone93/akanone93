// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Entity IDs: a prefix, an underscore and a `UUIDv7` in lower-case Crockford Base32.

use std::fmt;
use std::str::FromStr;

use uuid::{Builder, Uuid, Variant, Version};

use crate::{Clock, IdError, Random, base32};

fn parse_body(prefix: &str, text: &str) -> Result<Uuid, IdError> {
    let body = text
        .strip_prefix(prefix)
        .and_then(|rest| rest.strip_prefix('_'))
        .ok_or(IdError::Malformed)?;
    if body.len() != base32::LEN_128 || body.bytes().any(|byte| byte.is_ascii_uppercase()) {
        return Err(IdError::Malformed);
    }
    let bits = base32::decode(body.to_ascii_uppercase().as_bytes()).ok_or(IdError::Malformed)?;
    checked(Uuid::from_u128(bits))
}

/// The one check that every value passes which was not made here: only a `UUIDv7` is an ID.
fn checked(id: Uuid) -> Result<Uuid, IdError> {
    if id.get_version() != Some(Version::SortRand) || id.get_variant() != Variant::RFC4122 {
        return Err(IdError::Malformed);
    }
    Ok(id)
}

fn new_body(clock: &dyn Clock, random: &dyn Random) -> Uuid {
    let millis = u64::try_from(clock.now().unix_millis()).unwrap_or(0);
    let mut bytes = [0_u8; 10];
    random.fill(&mut bytes);
    Builder::from_unix_timestamp_millis(millis, &bytes).into_uuid()
}

macro_rules! entity_ids {
    ($($name:ident = $prefix:literal, $what:literal;)+) => {
        $(
            #[doc = concat!("ID of: ", $what, ". Made only by `new`, by `parse`, which refuses")]
            #[doc = concat!("every text that is not `", $prefix, "_` and a lower-case `UUIDv7`, and")]
            #[doc = "by `from_bytes`, which refuses every other UUID."]
            #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
            pub struct $name(Uuid);

            impl $name {
                /// The prefix of this kind of ID, without the underscore.
                pub const PREFIX: &'static str = $prefix;

                /// A new ID from the given time and random source.
                #[must_use]
                pub fn new(clock: &dyn Clock, random: &dyn Random) -> Self {
                    Self(new_body(clock, random))
                }

                /// Reads an ID.
                ///
                /// # Errors
                /// `Malformed` for a wrong prefix, length or character.
                pub fn parse(text: &str) -> Result<Self, IdError> {
                    parse_body($prefix, text).map(Self)
                }

                /// The 16 bytes of the ID, for the key of a row. They do not say of which kind the
                /// ID is; the column has to.
                #[must_use]
                pub const fn to_bytes(self) -> [u8; 16] {
                    self.0.into_bytes()
                }

                /// Reads the bytes of a column that holds IDs of this kind.
                ///
                /// # Errors
                /// `Malformed` for bytes that are no `UUIDv7`, as for their text.
                pub fn from_bytes(bytes: [u8; 16]) -> Result<Self, IdError> {
                    checked(Uuid::from_bytes(bytes)).map(Self)
                }
            }

            impl FromStr for $name {
                type Err = IdError;

                fn from_str(text: &str) -> Result<Self, IdError> {
                    Self::parse(text)
                }
            }

            impl fmt::Display for $name {
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    let body = base32::encode(self.0.as_u128()).to_ascii_lowercase();
                    write!(f, "{}_{body}", $prefix)
                }
            }

            impl fmt::Debug for $name {
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    fmt::Display::fmt(self, f)
                }
            }
        )+
    };
}

entity_ids! {
    InstitutionId = "ins", "institution";
    PartyId = "pty", "party, a person or organisation";
    RelationId = "rel", "relation between parties";
    DeviceId = "dev", "device registered with the wallet system";
    SessionId = "ses", "session";
    CredentialId = "cre", "credential";
    ApprovalId = "apr", "approval of a transaction by a customer";
    ConsentId = "cns", "consent";
    ApplicationId = "app", "application";
    VerificationId = "ver", "identity verification";
    LedgerAccountId = "lac", "ledger account";
    JournalId = "jnl", "journal";
    HoldId = "hld", "hold";
    WalletId = "wal", "wallet";
    BankAccountId = "acc", "linked bank account";
    MovementId = "mov", "movement";
    QuoteId = "qte", "quote";
    ScheduleId = "sch", "schedule";
    PayeeId = "pye", "payee";
    PaymentRequestId = "req", "payment request";
    BillerId = "bil", "biller";
    SavedBillerId = "sbl", "saved biller";
    CardId = "crd", "card";
    LoanId = "lon", "loan";
    SavingsId = "sav", "savings product instance";
    SavingsGroupId = "grp", "savings group";
    OutletId = "agt", "agent outlet";
    MerchantId = "mer", "merchant";
    ShopId = "sto", "shop";
    TillId = "til", "till";
    QrCodeId = "qrc", "QR code";
    PaymentLinkId = "lnk", "payment link";
    CompanyAccountId = "biz", "company account";
    BulkFileId = "blk", "bulk file";
    InvoiceId = "inv", "invoice";
    PartnerId = "ptn", "partner";
    MiniAppId = "mna", "mini app";
    OfferId = "ofr", "offer";
    MessageId = "msg", "message";
    CaseId = "cas", "case";
    ComplaintId = "cmp", "complaint";
    DisputeId = "dsp", "dispute";
    SettlementBatchId = "stb", "settlement batch";
    ReconciliationRunId = "rec", "reconciliation run";
    ReconciliationExceptionId = "exc", "reconciliation exception";
    ConfigVersionId = "cfg", "configuration version";
    EventId = "evt", "event";
    AuditEntryId = "aud", "audit entry";
    ReportId = "rpt", "report";
    MigrationRunId = "mig", "migration run";
    OutsideAccountId = "xac", "outside account";
    PrivateTextId = "nte", "private text";
    ConversationId = "cnv", "conversation with support";
    ServiceNoticeId = "ntc", "notice about a disturbed service";
    CellId = "cel", "cell, an institution and environment";
    StaffId = "stf", "staff person";
    StaffChangeId = "chg", "change that staff sign";
    MandateId = "mnd", "mandate";
    InstructionId = "itr", "instruction of the engine to an exit";
    PermitId = "prm", "permit of the guard";
    CauseId = "cau", "cause of a change of data";
    StopOrderId = "stp", "stop order of the watch";
    FindingId = "fnd", "finding of the watch";
    FraudReportId = "frp", "report of a fraud";
    StaffKeyListId = "skl", "list of the first staff keys";
    ContainerId = "ctr", "container of movements";
}

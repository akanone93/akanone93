// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A payee as it is read from the database, and the forms that leave the module.

use kit_contract::{Code, Masked, PersonalText, UuidText};
use kit_ids::{Instant, PayeeId};

use crate::fault::Fault;
use crate::queries::PayeeRow;
use crate::{TransferNameResult, TransferPayee, TransferPayeeKind, TransferPayeeState};

/// One payee of one owner.
pub(crate) struct Payee {
    pub(crate) id: String,
    pub(crate) kind: TransferPayeeKind,
    pub(crate) state: TransferPayeeState,
    pub(crate) saved: bool,
    pub(crate) masked: String,
    pub(crate) bank_code: Option<String>,
    pub(crate) nickname_ref: Option<String>,
    pub(crate) target_party: Option<String>,
    pub(crate) target_wallet: Option<String>,
    pub(crate) external_ref: Option<String>,
    pub(crate) last_check: Option<String>,
    last_result: Option<String>,
    count: i32,
    etag: i32,
    /// The keyed hash of the value it was saved for, in hexadecimal.
    pub(crate) value_hash: String,
    /// Creation, first and last payment.
    times: String,
}

impl Payee {
    pub(crate) fn of(row: PayeeRow) -> Result<Self, Fault> {
        let (
            id,
            kind,
            state,
            saved,
            masked,
            bank_code,
            nickname_ref,
            target_party,
            target_wallet,
            external_ref,
            last_check,
            last_result,
            count,
            etag,
            value_hash,
            times,
        ) = row;
        Ok(Self {
            id,
            kind: TransferPayeeKind::of(&kind).ok_or(Fault::Damaged("kind"))?,
            state: TransferPayeeState::of(&state).ok_or(Fault::Damaged("state"))?,
            saved,
            masked,
            bank_code,
            nickname_ref,
            target_party,
            target_wallet,
            external_ref,
            last_check,
            last_result,
            count,
            etag,
            value_hash,
            times,
        })
    }

    pub(crate) fn usable(&self) -> bool {
        matches!(
            self.state,
            TransferPayeeState::New | TransferPayeeState::Confirmed
        )
    }

    pub(crate) fn view(&self, nickname: Option<String>) -> Result<TransferPayee, Fault> {
        let mut times = self.times.split(' ').map(instant);
        let created_at = times.next().ok_or(Fault::Damaged("time"))??;
        let first = times.next().transpose()?;
        let last = times.next().transpose()?;
        let last_result = self.last_result.as_deref().map(result).transpose()?;
        Ok(TransferPayee {
            id: PayeeId::parse(&self.id).map_err(|_| Fault::Damaged("payee"))?,
            kind: self.kind,
            state: self.state,
            nickname: nickname.map(PersonalText::new),
            masked: masked(&self.masked)?,
            bank_code: self.bank_code.as_deref().map(code).transpose()?,
            saved: self.saved,
            last_result,
            first_paid_at: first,
            last_paid_at: last,
            payment_count: u32::try_from(self.count).map_err(|_| Fault::Damaged("count"))?,
            created_at,
            etag: code(&format!("v{}", self.etag))?,
        })
    }
}

pub(crate) fn result(word: &str) -> Result<TransferNameResult, Fault> {
    TransferNameResult::of(word).ok_or(Fault::Damaged("result"))
}

pub(crate) fn instant(text: &str) -> Result<Instant, Fault> {
    Instant::parse(text).map_err(|_| Fault::Damaged("time"))
}

pub(crate) fn code(text: &str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| Fault::Damaged("code"))
}

pub(crate) fn masked(text: &str) -> Result<Masked, Fault> {
    Masked::parse(text).map_err(|_| Fault::Damaged("masked"))
}

/// The usual text form of 16 bytes.
pub(crate) fn uuid(bytes: [u8; 16]) -> Result<UuidText, Fault> {
    let hex = format!("{:032x}", u128::from_be_bytes(bytes));
    let part = |from, to| hex.get(from..to).ok_or(Fault::Damaged("uuid"));
    let text = format!(
        "{}-{}-{}-{}-{}",
        part(0, 8)?,
        part(8, 12)?,
        part(12, 16)?,
        part(16, 20)?,
        part(20, 32)?
    );
    UuidText::parse(&text).map_err(|_| Fault::Damaged("uuid"))
}

/// The bytes of a UUID.
pub(crate) fn bytes(uuid: &str) -> Result<[u8; 16], Fault> {
    let digits: String = uuid.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&digits, 16).map_err(|_| Fault::Damaged("uuid"))?;
    Ok(number.to_be_bytes())
}

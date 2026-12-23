// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The code of a till and of a payment at an online shop.
//!
//! Apps of other banks read it too, so its picture shows more than the ID: name, town, currency
//! and sometimes an amount. The reader of this crate gives none of that on, because anybody can
//! print a picture; shop, till and amount come from the server that knows the ID.

use kit_money::{Currency, PositiveMoney};

use crate::{IdError, MAX_CODE_BYTES, PaymentLinkId, QrCodeId, ShortNumber, WebBase, emvco};

/// The template of the institution in the format, and in it the web name and the ID.
const INSTITUTION: u8 = 26;
const WEB_NAME: u8 = 0;
const ID: u8 = 1;

const LONGEST_WEB_NAME: usize = 32;
const LONGEST_NAME: usize = 25;
const LONGEST_TOWN: usize = 15;
const LONGEST_REFERENCE: usize = 25;
const LONGEST_AMOUNT: usize = 13;

/// What the code of a till names. Everything else about the payment is asked of the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TillTarget {
    /// The code of a till, or a code that a till has made for one payment.
    QrCode(QrCodeId),
    /// A payment at an online shop.
    PaymentLink(PaymentLinkId),
}

/// Whether the picture hangs at the till or was made for one payment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TillPayment {
    /// A poster: the customer enters the amount in this currency.
    Poster(Currency),
    /// One payment.
    Once {
        /// The amount to be paid.
        amount: PositiveMoney,
        /// The reference of the merchant, at most 25 characters.
        reference: String,
    },
}

/// Everything that the picture of a till shows. [`Self::write`] refuses what the format cannot
/// hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TillPicture {
    /// The ID that the picture carries.
    pub target: TillTarget,
    /// Templates of the national scheme as the country pack gives them, with their numbers from 27
    /// to 51.
    pub national: Vec<(u8, String)>,
    /// Category of the merchant, four digits.
    pub category: String,
    /// Country, two capital letters.
    pub country: String,
    /// Approved public name, at most 25 printable characters of ASCII.
    pub name: String,
    /// Town, at most 15 printable characters of ASCII.
    pub town: String,
    /// Poster, or amount and reference of one payment.
    pub payment: TillPayment,
    /// Number of the till; an online shop has none.
    pub till: Option<ShortNumber>,
}

impl TillPicture {
    /// The text of the picture for an institution with this web address.
    ///
    /// # Errors
    /// `Malformed` for a character or number that the format does not allow and for a currency
    /// without a number, `Length` for a value or a whole text that is too long.
    pub fn write(&self, base: &WebBase) -> Result<String, IdError> {
        let (kind, currency) = match &self.payment {
            TillPayment::Poster(currency) => ("11", *currency),
            TillPayment::Once { amount, .. } => ("12", amount.currency()),
        };
        let currency = currency.number().ok_or(IdError::Malformed)?;
        let mut text = emvco::object(0, "01")?;
        text.push_str(&emvco::object(1, kind)?);
        text.push_str(&emvco::object(INSTITUTION, &self.template(base)?)?);
        text.push_str(&self.national_templates()?);
        text.push_str(&emvco::object(
            52,
            exact(&self.category, 4, u8::is_ascii_digit)?,
        )?);
        text.push_str(&emvco::object(53, &format!("{currency:03}"))?);
        if let TillPayment::Once { amount, .. } = &self.payment {
            let amount = amount.money().to_decimal_text();
            text.push_str(&emvco::object(54, printable(&amount, LONGEST_AMOUNT)?)?);
        }
        let country = exact(&self.country, 2, u8::is_ascii_uppercase)?;
        text.push_str(&emvco::object(58, country)?);
        text.push_str(&emvco::object(59, printable(&self.name, LONGEST_NAME)?)?);
        text.push_str(&emvco::object(60, printable(&self.town, LONGEST_TOWN)?)?);
        let more = self.additional()?;
        if !more.is_empty() {
            text.push_str(&emvco::object(62, &more)?);
        }
        let text = emvco::with_check(&text);
        if text.len() > MAX_CODE_BYTES {
            return Err(IdError::Length);
        }
        Ok(text)
    }

    fn template(&self, base: &WebBase) -> Result<String, IdError> {
        let web_name = base.reverse_name();
        let id = match self.target {
            TillTarget::QrCode(id) => id.to_string(),
            TillTarget::PaymentLink(id) => id.to_string(),
        };
        let web_name = emvco::object(WEB_NAME, printable(&web_name, LONGEST_WEB_NAME)?)?;
        Ok(web_name + &emvco::object(ID, &id)?)
    }

    fn national_templates(&self) -> Result<String, IdError> {
        let mut templates: Vec<&(u8, String)> = self.national.iter().collect();
        templates.sort();
        let numbers = templates.iter().map(|(number, _)| *number);
        let known = numbers.clone().all(|number| (27..=51).contains(&number));
        if !known || !numbers.is_sorted_by(|left, right| left < right) {
            return Err(IdError::Malformed);
        }
        let mut text = String::new();
        for (number, template) in templates {
            if emvco::read(template).is_none_or(|objects| objects.is_empty()) {
                return Err(IdError::Malformed);
            }
            text.push_str(&emvco::object(*number, template)?);
        }
        Ok(text)
    }

    fn additional(&self) -> Result<String, IdError> {
        let mut text = String::new();
        if let TillPayment::Once { reference, .. } = &self.payment {
            text.push_str(&emvco::object(5, printable(reference, LONGEST_REFERENCE)?)?);
        }
        if let Some(till) = &self.till {
            text.push_str(&emvco::object(7, till.digits())?);
        }
        Ok(text)
    }
}

fn exact(text: &str, length: usize, allowed: fn(&u8) -> bool) -> Result<&str, IdError> {
    let fits = text.len() == length && text.bytes().all(|byte| allowed(&byte));
    fits.then_some(text).ok_or(IdError::Malformed)
}

fn printable(text: &str, longest: usize) -> Result<&str, IdError> {
    if !text.bytes().all(|byte| matches!(byte, b' '..=b'~')) {
        return Err(IdError::Malformed);
    }
    let fits = (1..=longest).contains(&text.len());
    fits.then_some(text).ok_or(IdError::Length)
}

/// What a text in the format of a till is for the reader of one institution.
pub(crate) enum TillCode {
    /// It names this ID of the institution.
    Own(TillTarget),
    /// It is a fitting code without a template of the institution.
    OfOthers,
}

/// Whether the text says of itself that it is in the format of a till.
pub(crate) fn claims_format(text: &str) -> bool {
    text.starts_with("00")
}

/// Reads the code of a till. Objects that are not known here are accepted; `None` is the answer to
/// a wrong length, a second object of the same number, a wrong check or a broken template.
pub(crate) fn read(text: &str, base: &WebBase) -> Option<TillCode> {
    let objects = emvco::read_checked(text)?;
    let version = objects.first() == Some(&(0, "01"));
    let kind = matches!(emvco::find(&objects, 1), None | Some("11" | "12"));
    if !version || !kind {
        return None;
    }
    let Some(template) = emvco::find(&objects, INSTITUTION) else {
        return Some(TillCode::OfOthers);
    };
    let template = emvco::read(template)?;
    if emvco::find(&template, WEB_NAME)? != base.reverse_name() {
        return Some(TillCode::OfOthers);
    }
    let id = emvco::find(&template, ID)?;
    let code = QrCodeId::parse(id).map(TillTarget::QrCode);
    let target = code.or_else(|_| PaymentLinkId::parse(id).map(TillTarget::PaymentLink));
    target.ok().map(TillCode::Own)
}

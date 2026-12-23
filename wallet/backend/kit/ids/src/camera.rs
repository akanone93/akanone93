// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The content of codes that a camera reads: writer and strict reader. Nothing is drawn and
//! nothing that is read is ever opened.

use std::fmt;

use kit_class::Secret;
use kit_money::{Currency, Money, PositiveMoney};

use crate::till::{self, TillCode, TillTarget};
use crate::{CodeError, IdError, Inside, PaymentLinkId, QrCodeId, RandomToken, WalletNumber};

/// The longest text that the reader looks at.
pub const MAX_CODE_BYTES: usize = 512;

/// The `code` of an institution: 3 to 32 of `a-z`, `0-9` and `-`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InstitutionCode(String);

impl InstitutionCode {
    /// Reads the code as the configuration holds it, in lower case.
    ///
    /// # Errors
    /// `Malformed` for another length or character.
    pub fn parse(text: &str) -> Result<Self, IdError> {
        let allowed = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
        if !(3..=32).contains(&text.len()) || !text.bytes().all(allowed) {
            return Err(IdError::Malformed);
        }
        Ok(Self(text.to_owned()))
    }

    fn in_picture(&self) -> String {
        self.0.to_ascii_uppercase()
    }

    fn from_picture(text: &str) -> Option<Self> {
        if text.bytes().any(|byte| byte.is_ascii_lowercase()) {
            return None;
        }
        Self::parse(&text.to_ascii_lowercase()).ok()
    }
}

/// The web address of the institution in front of receipts and payment links.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebBase(String);

impl WebBase {
    /// Reads an address of the form `https://host/path/`.
    ///
    /// # Errors
    /// `Malformed` for another scheme, a missing host or final `/`, a query, a fragment,
    /// user information, or a character that is not printable ASCII.
    pub fn parse(text: &str) -> Result<Self, IdError> {
        let rest = text.strip_prefix("https://").ok_or(IdError::Malformed)?;
        let forbidden = |byte: u8| !byte.is_ascii_graphic() || b"?#@\\".contains(&byte);
        if rest.starts_with('/') || !rest.ends_with('/') || rest.bytes().any(forbidden) {
            return Err(IdError::Malformed);
        }
        if text.len() > MAX_CODE_BYTES / 2 {
            return Err(IdError::Length);
        }
        Ok(Self(text.to_owned()))
    }

    /// The host in reverse order and in lower case, `et.examplebank.wallet`, by which the code of
    /// a till names the institution.
    pub(crate) fn reverse_name(&self) -> String {
        let address = self.0.strip_prefix("https://").unwrap_or_default();
        let host = address.split(['/', ':']).next().unwrap_or_default();
        let parts: Vec<&str> = host.rsplit('.').collect();
        parts.join(".").to_ascii_lowercase()
    }
}

/// The kind of a code, for a reader to say which it accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeForm {
    /// Till, or payment at an online shop.
    Till,
    /// Receive code of a person, `WR`.
    Receive,
    /// Outlet of an agent, `WO`.
    Outlet,
    /// Payer code, `WP`.
    Payer,
    /// Sign-in at a browser, `WS`.
    WebSignIn,
    /// Confirmation in person, `WI`.
    InPerson,
    /// Receipt or letter.
    Receipt,
    /// Payment link.
    PaymentLink,
}

/// The content of a code of the forms that only this system reads. Its `Debug` shows no number, no amount and no random value. It can hold a
/// credential and therefore cannot be copied.
#[derive(Debug, PartialEq, Eq)]
pub enum CameraCode {
    /// Receive code of a person, with or without a chosen amount.
    Receive {
        /// Institution of the receiver.
        institution: InstitutionCode,
        /// Wallet number of the receiver.
        number: WalletNumber,
        /// Amount that the receiver has chosen.
        amount: Option<PositiveMoney>,
    },
    /// Outlet of an agent.
    Outlet {
        /// Institution of the outlet.
        institution: InstitutionCode,
        /// The code of the outlet.
        code: QrCodeId,
    },
    /// Payer code.
    Payer {
        /// Institution of the payer.
        institution: InstitutionCode,
        /// The secret of the code.
        token: RandomToken,
    },
    /// Sign-in at a browser.
    WebSignIn {
        /// Institution of the browser page.
        institution: InstitutionCode,
        /// The secret of the sign-in.
        token: RandomToken,
    },
    /// Confirmation in person.
    InPerson {
        /// Institution that asks.
        institution: InstitutionCode,
        /// The secret of the confirmation.
        token: RandomToken,
    },
    /// Receipt or letter.
    Receipt(RandomToken),
    /// Payment link.
    PaymentLink(PaymentLinkId),
}

impl CameraCode {
    /// The kind of this code.
    #[must_use]
    pub fn form(&self) -> CodeForm {
        match self {
            Self::Receive { .. } => CodeForm::Receive,
            Self::Outlet { .. } => CodeForm::Outlet,
            Self::Payer { .. } => CodeForm::Payer,
            Self::WebSignIn { .. } => CodeForm::WebSignIn,
            Self::InPerson { .. } => CodeForm::InPerson,
            Self::Receipt(_) => CodeForm::Receipt,
            Self::PaymentLink(_) => CodeForm::PaymentLink,
        }
    }

    /// The text of the picture, protected because it can hold a number or a credential. `base` is
    /// used by receipts and payment links only.
    #[must_use]
    pub fn write(&self, base: &WebBase) -> Secret<String> {
        let own = |mark: &str, institution: &InstitutionCode, rest: &str| {
            format!("{mark}:{}:{rest}", institution.in_picture())
        };
        Secret::new(match self {
            Self::Receive {
                institution,
                number,
                amount,
            } => {
                let amount = amount.map_or_else(String::new, |chosen| {
                    format!(":{}:{}", chosen.minor_units(), chosen.currency().code())
                });
                let number = number.reveal_for(&Inside);
                own("WR", institution, &format!("{number}{amount}"))
            }
            Self::Outlet { institution, code } => {
                own("WO", institution, &code.to_string().to_ascii_uppercase())
            }
            Self::Payer { institution, token } => own("WP", institution, token.reveal_for(&Inside)),
            Self::WebSignIn { institution, token } => {
                own("WS", institution, token.reveal_for(&Inside))
            }
            Self::InPerson { institution, token } => {
                own("WI", institution, token.reveal_for(&Inside))
            }
            Self::Receipt(token) => format!("{}{}", base.0, token.reveal_for(&Inside)),
            Self::PaymentLink(link) => format!("{}{link}", base.0),
        })
    }
}

/// What a camera has read.
#[derive(Debug, PartialEq, Eq)]
pub enum ScannedCode {
    /// The code of a till or of a payment at an online shop. Name and amount of its picture are not
    /// given on; [`crate::TillPicture`] writes it.
    Till(TillTarget),
    /// A code of another form.
    Own(CameraCode),
}

impl ScannedCode {
    /// Reads a code and accepts only the forms named in `accepted`.
    ///
    /// # Errors
    /// `TooLong` above [`MAX_CODE_BYTES`], `Unknown` for any text that no form of this
    /// reader writes, also an address that does not start with `base`, `NotAccepted`
    /// for a known form that is not named, and `OtherInstitution` for the code of a till that does
    /// not name the institution with the address `base`.
    pub fn read(text: &str, accepted: &[CodeForm], base: &WebBase) -> Result<Self, CodeError> {
        if text.len() > MAX_CODE_BYTES {
            return Err(CodeError::TooLong);
        }
        let is_accepted = |form| {
            let named = accepted.contains(&form);
            named.then_some(()).ok_or(CodeError::NotAccepted)
        };
        if till::claims_format(text) {
            let code = till::read(text, base).ok_or(CodeError::Unknown)?;
            is_accepted(CodeForm::Till)?;
            return match code {
                TillCode::Own(target) => Ok(Self::Till(target)),
                TillCode::OfOthers => Err(CodeError::OtherInstitution),
            };
        }
        let code = match text.strip_prefix(base.0.as_str()) {
            Some(end) => read_address(end),
            None => read_own(text),
        }
        .ok_or(CodeError::Unknown)?;
        is_accepted(code.form())?;
        Ok(Self::Own(code))
    }
}

fn read_address(end: &str) -> Option<CameraCode> {
    if end.starts_with("lnk_") {
        PaymentLinkId::parse(end).ok().map(CameraCode::PaymentLink)
    } else {
        RandomToken::parse(end).ok().map(CameraCode::Receipt)
    }
}

fn read_own(text: &str) -> Option<CameraCode> {
    let mut parts = text.split(':');
    let mark = parts.next()?;
    let institution = InstitutionCode::from_picture(parts.next()?)?;
    let value = parts.next()?;
    let code = match mark {
        "WR" => return read_receive(institution, value, parts),
        "WO" if value.bytes().all(|byte| !byte.is_ascii_lowercase()) => CameraCode::Outlet {
            institution,
            code: QrCodeId::parse(&value.to_ascii_lowercase()).ok()?,
        },
        "WP" => CameraCode::Payer {
            institution,
            token: RandomToken::parse(value).ok()?,
        },
        "WS" => CameraCode::WebSignIn {
            institution,
            token: RandomToken::parse(value).ok()?,
        },
        "WI" => CameraCode::InPerson {
            institution,
            token: RandomToken::parse(value).ok()?,
        },
        _ => return None,
    };
    parts.next().is_none().then_some(code)
}

fn read_receive<'a>(
    institution: InstitutionCode,
    number: &str,
    mut rest: impl Iterator<Item = &'a str>,
) -> Option<CameraCode> {
    if number.contains(' ') {
        return None;
    }
    let number = WalletNumber::parse(number).ok()?;
    let amount = match (rest.next(), rest.next(), rest.next()) {
        (None, ..) => None,
        (Some(units), Some(currency), None) => {
            let canonical =
                !units.starts_with('0') && units.bytes().all(|byte| byte.is_ascii_digit());
            if !canonical {
                return None;
            }
            let currency = Currency::parse(currency).ok()?;
            let amount = Money::new(currency, units.parse().ok()?);
            Some(amount.require_positive().ok()?)
        }
        _ => return None,
    };
    Some(CameraCode::Receive {
        institution,
        number,
        amount,
    })
}

impl fmt::Display for InstitutionCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

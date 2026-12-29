// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one-time code on its way: `message.Send` to a number, over the sealed channel.

use std::fmt::Write as _;
use std::path::Path;

use aws_lc_rs::hmac;
use identity::IdentityCodePurpose as Purpose;
use kit_contract::{Code, PersonalText, UuidText, Wire as _};
use kit_program::ask::intention;

/// The key of the text of a code.
const TEMPLATE: &str = "identity.code";

/// The number is opened here: to send it to `messages`.
struct SentToMessages;

impl kit_class::Purpose for SentToMessages {
    fn name(&self) -> &'static str {
        "identity.messages"
    }
}

/// Makes the key of one `message.Send`. A code has few digits and `messages` stores the key
/// of a call, so the key is keyed with a secret of this program.
#[derive(Clone)]
pub(crate) struct SendKeys(hmac::Key);

impl SendKeys {
    /// From the file `module` in the folder of keys, so that a repeat after a restart has the
    /// same key.
    pub(crate) fn load(folder: &Path) -> Option<Self> {
        let secret = std::fs::read(folder.join("module")).ok()?;
        (!secret.is_empty()).then(|| Self::of(&secret))
    }

    fn of(secret: &[u8]) -> Self {
        Self(hmac::Key::new(hmac::HMAC_SHA256, secret))
    }

    /// The body and the key of the call that sends this code.
    pub(crate) fn request(
        &self,
        phone: &PersonalText,
        code: &str,
        purpose: Purpose,
    ) -> Option<(Vec<u8>, UuidText)> {
        let number = phone.reveal_for(&SentToMessages);
        let purpose = match purpose {
            Purpose::SignIn => "sign_in",
            Purpose::PhoneChange => "phone_change",
            Purpose::Recovery => return None,
        };
        let mut tag = hmac::Context::with_key(&self.0);
        for part in ["message.Send", number, code] {
            tag.update(&u64::try_from(part.len()).ok()?.to_be_bytes());
            tag.update(part.as_bytes());
        }
        let tag = tag.sign();
        let mut text = String::new();
        for byte in tag.as_ref() {
            write!(text, "{byte:02x}").ok()?;
        }
        let request = messages::SendRequest {
            template_key: Code::parse(TEMPLATE).ok()?,
            party_id: None,
            number: Some(PersonalText::new(number.to_owned())),
            code: Some(PersonalText::new(code.to_owned())),
            subject_ref: None,
            language: None,
            values: vec![messages::MessageValue {
                name: Code::parse("purpose").ok()?,
                money: None,
                date: None,
                masked_account: None,
                party_id: None,
                text: Some(PersonalText::new(purpose.to_owned())),
            }],
            document_refs: Vec::new(),
        };
        let body = serde_json::to_vec(&request.write()).ok()?;
        Some((body, intention(&[&text])?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: IDN-022.
    #[test]
    fn a_repeat_has_one_key_and_another_code_or_number_another_one() {
        let keys = SendKeys::of(b"secret");
        let of = |keys: &SendKeys, number: &str, code: &str| {
            let phone = PersonalText::new(number.to_owned());
            let (body, key) = keys.request(&phone, code, Purpose::SignIn).unwrap();
            (String::from_utf8(body).unwrap(), key.as_str().to_owned())
        };
        let (body, key) = of(&keys, "+15550100200", "493817");
        assert!(body.contains("+15550100200") && body.contains("493817"));
        assert!(body.contains(TEMPLATE));
        assert_eq!(of(&keys, "+15550100200", "493817").1, key);
        assert_ne!(of(&keys, "+15550100200", "493818").1, key);
        assert_ne!(of(&keys, "+15550100201", "493817").1, key);
        // Without the secret of the program the key says nothing about the code.
        let other = SendKeys::of(b"other");
        assert_ne!(of(&other, "+15550100200", "493817").1, key);
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rules that need no database: journeys, levels, ages, codes and images.

use crate::OnboardingKind;
use crate::ports::Pack;
use kit_ids::Random;

use crate::ports::JourneyRule;
use crate::{OnboardingDocumentKind, OnboardingJourneyStep, OnboardingMediaType};

/// Steps that a module of this program can carry out (onboarding.md §15.1).
pub(crate) const STEPS: &[&str] = &[
    "phone",
    "language",
    "terms",
    "consents",
    "personal_data",
    "document",
    "register",
    "face",
    "address",
    "occupation_funds",
    "tax_residence",
    "organisation_data",
    "organisation_documents",
    "owners",
    "representatives",
    "screening",
    "pin",
    "biometrics",
    "first_wallet",
    "done",
];

/// Steps that no submission of the applicant completes.
pub(crate) const SYSTEM_STEPS: &[&str] =
    &["screening", "pin", "biometrics", "first_wallet", "done"];

/// Whether an order and selection of steps fits the rule; the broken rule is named
/// (`ONB-001`).
///
/// # Errors
/// The name of the rule that is broken.
pub fn check_journey(rule: &JourneyRule, steps: &[OnboardingJourneyStep]) -> Result<(), String> {
    let codes: Vec<&str> = steps.iter().map(|step| step.code.as_str()).collect();
    for (place, code) in codes.iter().enumerate() {
        if !STEPS.contains(code) {
            return Err(format!("unknown:{code}"));
        }
        if codes
            .iter()
            .skip(place.saturating_add(1))
            .any(|c| c == code)
        {
            return Err(format!("twice:{code}"));
        }
    }
    if codes.first() != Some(&"phone") {
        return Err("first:phone".to_owned());
    }
    for needed in rule.mandatory.iter().chain(&rule.added) {
        let left_out = rule.simplified && rule.simplified_omits.contains(needed);
        let held = steps
            .iter()
            .any(|step| step.code.as_str() == needed && !step.optional);
        if !held && !left_out {
            return Err(format!("mandatory:{needed}"));
        }
    }
    let place = |wanted: &str| codes.iter().position(|code| *code == wanted);
    for (first, second) in &rule.before {
        if let Some(second_at) = place(second)
            && place(first).is_none_or(|first_at| first_at > second_at)
        {
            return Err(format!("before:{first}:{second}"));
        }
    }
    Ok(())
}

/// Whether the pack defines `level1` and each level that is used (`ONB-014`).
#[must_use]
pub fn levels_defined(levels: &[String], used: &[String]) -> bool {
    levels.iter().any(|level| level == "level1") && used.iter().all(|u| levels.contains(u))
}

/// Whether `to` is a higher level than `from`; unknown levels are not higher.
pub(crate) fn higher(levels: &[String], from: &str, to: &str) -> bool {
    let place = |wanted: &str| levels.iter().position(|level| level == wanted);
    match (place(from), place(to)) {
        (Some(from), Some(to)) => to > from,
        (None, Some(_)) => from == "level0",
        _ => false,
    }
}

/// Whether the person born then is at least `age` years old today; both as `YYYY-MM-DD`.
pub(crate) fn old_enough(date_of_birth: &str, today: &str, age: u16) -> bool {
    let shaped = |text: &str| {
        text.len() == 10
            && text.bytes().enumerate().all(|(i, b)| {
                if i == 4 || i == 7 {
                    b == b'-'
                } else {
                    b.is_ascii_digit()
                }
            })
    };
    if !shaped(date_of_birth) || !shaped(today) {
        return false;
    }
    let (Some(year), Some(rest)) = (today.get(..4), today.get(4..)) else {
        return false;
    };
    let Some(year) = year.parse::<u16>().ok().and_then(|y| y.checked_sub(age)) else {
        return false;
    };
    let latest = format!("{year:04}{rest}");
    date_of_birth <= latest.as_str()
}

/// A code of `length` digits, each value equally likely.
pub(crate) fn new_code(random: &dyn Random, length: u32) -> String {
    let length = length.clamp(6, 8);
    let span = 10_u64.saturating_pow(length);
    let whole = (u64::from(u32::MAX).saturating_add(1))
        .checked_div(span)
        .unwrap_or(1)
        .saturating_mul(span);
    loop {
        let mut bytes = [0_u8; 4];
        random.fill(&mut bytes);
        let value = u64::from(u32::from_be_bytes(bytes));
        if value < whole {
            let code = value.checked_rem(span).unwrap_or_default();
            let width = usize::try_from(length).unwrap_or(8);
            return format!("{code:0width$}");
        }
    }
}

/// A telephone number in international form.
pub(crate) fn is_phone(text: &str) -> bool {
    text.strip_prefix('+').is_some_and(|digits| {
        (8..=15).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())
    })
}

/// The number with all but the last two digits hidden.
pub(crate) fn masked(phone: &str) -> String {
    let shown = phone.len().saturating_sub(2);
    format!("*** {}", phone.get(shown..).unwrap_or_default())
}

/// The kinds of pictures that a step takes.
pub(crate) fn kinds_of(step: &str) -> &'static [OnboardingDocumentKind] {
    use OnboardingDocumentKind as K;
    match step {
        "document" => &[K::IdentityFront, K::IdentityBack],
        "face" => &[K::Selfie, K::LivenessRecord],
        "organisation_documents" => &[K::OrganisationPaper],
        _ => &[],
    }
}

/// Whether the content begins as its media type says; a recording only for liveness.
pub(crate) fn is_of_type(content: &[u8], media: OnboardingMediaType) -> bool {
    match media {
        OnboardingMediaType::Jpeg => content.starts_with(&[0xff, 0xd8, 0xff]),
        OnboardingMediaType::Png => content.starts_with(b"\x89PNG\r\n\x1a\n"),
        OnboardingMediaType::Pdf => content.starts_with(b"%PDF-"),
        OnboardingMediaType::Video => content.get(4..8) == Some(b"ftyp"),
    }
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Bytes as two hexadecimal digits each.
pub(crate) fn in_hex(bytes: &[u8]) -> String {
    let digit = |half: u8| char::from_digit(u32::from(half), 16).unwrap_or('0');
    bytes
        .iter()
        .flat_map(|b| [digit(b >> 4), digit(b & 0xf)])
        .collect()
}

/// The bytes of a base64 text; `None` for any other text.
pub(crate) fn from_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut held, mut bits) = (0_u32, 0_u32);
    for byte in text.trim_end_matches('=').bytes() {
        let value = ALPHABET.iter().position(|b| *b == byte)?;
        held = (held.wrapping_shl(6) | u32::try_from(value).ok()?) & 0x00ff_ffff;
        bits = bits.saturating_add(6);
        if bits >= 8 {
            bits = bits.saturating_sub(8);
            out.push(u8::try_from(held.wrapping_shr(bits) & 0xff).ok()?);
        }
    }
    Some(out)
}

/// The base64 text of bytes.
pub(crate) fn to_base64(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut three = [0_u8; 3];
        for (to, from) in three.iter_mut().zip(chunk) {
            *to = *from;
        }
        let [a, b, c] = three;
        let value = u32::from_be_bytes([0, a, b, c]);
        for (place, shift) in [18_u32, 12, 6, 0].into_iter().enumerate() {
            let index = usize::try_from(value.wrapping_shr(shift) & 0x3f).unwrap_or(0);
            let letter = ALPHABET.get(index).copied().unwrap_or(b'A');
            out.push(if place > chunk.len() {
                '='
            } else {
                char::from(letter)
            });
        }
    }
    out
}

/// Whether a person born then may have an application of this kind today (`ONB-061`): an own
/// one from the age at which no guardian is needed, that of a minor below it.
pub(crate) fn of_age(pack: &Pack, kind: OnboardingKind, date_of_birth: &str) -> bool {
    let today = pack.today.to_string();
    let old = |age: u16| old_enough(date_of_birth, &today, age);
    match (kind, pack.minor) {
        (OnboardingKind::Minor, Some(rule)) => old(rule.lowest_age) && !old(rule.guardian_below),
        (OnboardingKind::Minor, None) => false,
        (_, rule) => old(pack
            .minimum_age
            .max(rule.map_or(0, |rule| rule.guardian_below))),
    }
}

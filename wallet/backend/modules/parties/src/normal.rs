// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The forms in which values are compared, and the forms that are refused (PTY-004). Names
//! in any script and with any number of parts; no fixed form of identity numbers.

use icu_normalizer::{ComposingNormalizerBorrowed, DecomposingNormalizerBorrowed};
use icu_properties::CodePointMapData;
use icu_properties::props::{GeneralCategory, GeneralCategoryGroup};
use kit_ids::CalendarDate;

use crate::Fault;

/// The longest name, number or address part that is taken, in characters.
const MAX_TEXT: usize = 200;

/// The codes of ISO 3166-1.
const COUNTRIES: &str = "AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ BA BB BD BE BF BG BH \
BI BJ BL BM BN BO BQ BR BS BT BV BW BY BZ CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY \
CZ DE DJ DK DM DO DZ EC EE EG EH ER ES ET FI FJ FK FM FO FR GA GB GD GE GF GG GH GI GL GM GN GP \
GQ GR GS GT GU GW GY HK HM HN HR HT HU ID IE IL IM IN IO IQ IR IS IT JE JM JO JP KE KG KH KI KM \
KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MM MN MO MP MQ MR \
MS MT MU MV MW MX MY MZ NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PN PR PS \
PT PW PY QA RE RO RS RU RW SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ TC TD \
TF TG TH TJ TK TL TM TN TO TR TT TV TW TZ UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS YE YT ZA \
ZM ZW";

/// A value that is neither empty, too long, nor holds control characters.
pub(crate) fn text<'a>(value: &'a str, field: &'static str) -> Result<&'a str, Fault> {
    let fits = !value.trim().is_empty()
        && value.chars().count() <= MAX_TEXT
        && !value.chars().any(char::is_control);
    fits.then_some(value).ok_or(Fault::field(field))
}

pub(crate) fn country<'a>(value: &'a str, field: &'static str) -> Result<&'a str, Fault> {
    let known = COUNTRIES.split(' ').any(|code| code == value);
    known.then_some(value).ok_or(Fault::field(field))
}

/// A date of birth that is a real day, not after `today` and at most 130 years before it.
pub(crate) fn birth_date(value: &str, today: &str) -> Result<String, Fault> {
    let field = || Fault::field("date_of_birth");
    let date = CalendarDate::parse(value).map_err(|_| field())?.to_string();
    let (year, rest) = today.split_at_checked(4).ok_or_else(field)?;
    let first = year.parse::<u16>().ok().and_then(|y| y.checked_sub(130));
    let oldest = format!("{:04}{rest}", first.ok_or_else(field)?);
    let fits = date.as_str() <= today && date >= oldest;
    fits.then_some(date).ok_or_else(field)
}

/// A phone number in the form E.164.
pub(crate) fn phone(value: &str) -> Result<&str, Fault> {
    let fits = value.strip_prefix('+').is_some_and(|digits| {
        (2..=15).contains(&digits.len())
            && digits.bytes().all(|b| b.is_ascii_digit())
            && !digits.starts_with('0')
    });
    fits.then_some(value).ok_or(Fault::field("phone"))
}

/// An email address in the form in which it is compared.
pub(crate) fn email(value: &str) -> Result<String, Fault> {
    let parts = value.split_once('@');
    let fits = value.len() <= 254
        && !value.chars().any(|c| c.is_control() || c.is_whitespace())
        && parts.is_some_and(|(a, b)| !a.is_empty() && !b.is_empty() && !b.contains('@'));
    fits.then(|| value.to_lowercase())
        .ok_or(Fault::field("email"))
}

fn kept(c: char, drop: GeneralCategoryGroup) -> bool {
    !drop.contains(CodePointMapData::<GeneralCategory>::new().get(c))
}

/// A number of a register as it is compared: NFKC, capitals, without spaces and punctuation.
pub(crate) fn number(value: &str) -> Result<String, Fault> {
    let drop = GeneralCategoryGroup::Punctuation.union(GeneralCategoryGroup::Separator);
    let form = ComposingNormalizerBorrowed::new_nfkc().normalize(value);
    let out: String = form.chars().filter(|c| kept(*c, drop)).collect();
    let fits =
        !out.is_empty() && out.chars().count() <= MAX_TEXT && !out.chars().any(char::is_control);
    fits.then(|| out.to_uppercase())
        .ok_or(Fault::field("number"))
}

/// The parts of a name as they are compared (parties.md §4 item 4).
pub(crate) fn name_parts(value: &str) -> Vec<String> {
    let drop = GeneralCategoryGroup::Mark
        .union(GeneralCategoryGroup::Punctuation)
        .union(GeneralCategoryGroup::Control)
        .union(GeneralCategoryGroup::Format);
    let apart = DecomposingNormalizerBorrowed::new_nfkd().normalize(value);
    let bare: String = apart
        .chars()
        .filter(|c| c.is_whitespace() || kept(*c, drop))
        .collect();
    let lower = bare.to_lowercase();
    let form = ComposingNormalizerBorrowed::new_nfkc().normalize(&lower);
    form.split_whitespace().map(str::to_owned).collect()
}

/// Whether a text of a search is partial or holds a wildcard (PTY-012).
pub(crate) fn is_partial(value: &str) -> bool {
    let text = value.trim();
    text.contains(['*', '?', '%', '_', '[', ']', '…']) || text.ends_with(['.', '-'])
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: PTY-004.
    #[test]
    fn values_outside_their_format_are_refused() {
        for bad in ["0911", "+0911223344", "+25191122334455667", "+2519a", "+"] {
            assert!(phone(bad).is_err(), "{bad}");
        }
        assert!(phone("+251900000001").is_ok());
        assert!(country("ZZ", "f").is_err() && country("ET", "f").is_ok());
        let today = "2026-03-10";
        for bad in ["2026-03-11", "1896-03-09", "2025-02-30", "1990"] {
            assert!(birth_date(bad, today).is_err(), "{bad}");
        }
        assert!(birth_date("1896-03-10", today).is_ok() && birth_date(today, today).is_ok());
    }

    // Verifies: PTY-011, PTY-012.
    #[test]
    fn names_compare_in_any_script_without_marks_and_punctuation() {
        assert_eq!(name_parts("  José  O'Néil "), ["jose", "oneil"]);
        assert_eq!(name_parts("ＡＢＥ"), ["abe"]);
        assert_eq!(name_parts("አበበ ከበደ"), ["አበበ", "ከበደ"]);
        assert_eq!(name_parts("李"), ["李"]);
        assert_eq!(number("ab-12 34").unwrap_or_default(), "AB1234");
    }
}

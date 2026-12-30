// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The objects of the `EMVCo` format for codes that a merchant shows: two digits for the number, two
//! digits for the length in characters, and the value.

use crate::IdError;

/// The object that carries the check. It is always the last one.
const CHECK: u8 = 63;

/// The number, the length and the value of one object.
///
/// # Errors
/// `Length` for an empty value or one of more than 99 characters.
pub(crate) fn object(number: u8, value: &str) -> Result<String, IdError> {
    let length = value.chars().count();
    if !(1..=99).contains(&length) {
        return Err(IdError::Length);
    }
    Ok(format!("{number:02}{length:02}{value}"))
}

/// Adds the check over everything before and over its own number and length.
pub(crate) fn with_check(objects: &str) -> String {
    let checked = format!("{objects}{CHECK:02}04");
    let check = crc(&checked);
    format!("{checked}{check:04X}")
}

/// The objects of a text that ends with a fitting check; `None` for every other text.
pub(crate) fn read_checked(text: &str) -> Option<Vec<(u8, &str)>> {
    let objects = read(text)?;
    let (number, check) = objects.last()?;
    let checked = text.strip_suffix(check)?;
    let fits = *number == CHECK && *check == format!("{:04X}", crc(checked));
    fits.then_some(objects)
}

/// The objects of a text or of a template inside one; `None` for a wrong length or a second object
/// of the same number.
pub(crate) fn read(text: &str) -> Option<Vec<(u8, &str)>> {
    let mut objects: Vec<(u8, &str)> = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let number = two_digits(rest.get(..2)?)?;
        let length = usize::from(two_digits(rest.get(2..4)?)?);
        let value = rest.get(4..)?;
        let end = value
            .char_indices()
            .map(|(start, _)| start)
            .chain([value.len()])
            .nth(length)?;
        let (value, after) = value.split_at_checked(end)?;
        if length == 0 || find(&objects, number).is_some() {
            return None;
        }
        objects.push((number, value));
        rest = after;
    }
    Some(objects)
}

/// The value of the object with this number.
pub(crate) fn find<'a>(objects: &[(u8, &'a str)], number: u8) -> Option<&'a str> {
    objects
        .iter()
        .find(|(known, _)| *known == number)
        .map(|(_, value)| *value)
}

fn two_digits(text: &str) -> Option<u8> {
    let digits = text.bytes().all(|byte| byte.is_ascii_digit());
    digits.then(|| text.parse().ok())?
}

/// CRC-16 with the polynomial `1021`, which starts with `FFFF`.
fn crc(text: &str) -> u16 {
    text.bytes().fold(0xFFFF, |crc, byte| {
        (0..8).fold(crc ^ (u16::from(byte) << 8), |crc, _| {
            let shifted = crc << 1;
            if crc & 0x8000 == 0 {
                shifted
            } else {
                shifted ^ 0x1021
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: ARC-057.
    #[test]
    fn the_check_is_the_one_of_the_format() {
        assert_eq!(crc("123456789"), 0x29B1);
        assert_eq!(crc(""), 0xFFFF);
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Menu pages without a content: choices, navigation, length (`RCH-051`), numbers that stay
//! over releases (`RCH-052`) and the cost of a session (`RCH-065`).

use std::collections::{BTreeMap, BTreeSet};

use super::alphabet::{fits, is_clean};
use super::secret::{PageWords, around, asks_for_pin};
use crate::ReachError;

/// The most choices of one page; going back, to the start and more are not counted.
pub const MAX_CHOICES: usize = 6;
/// The number that shows more.
pub const MORE: u8 = 98;
/// How long the number of a removed choice stays unused.
pub const UNUSED_DAYS: u32 = 180;

/// The words of one language that stand on menu pages beside the text of the page.
#[derive(Clone, Default, Debug)]
pub struct MenuWords {
    /// After `0`.
    pub back: String,
    /// After `00`.
    pub start: String,
    /// After `98`.
    pub more: String,
    /// What a session costs, with `{v}` for the amount.
    pub cost: String,
    /// How to go on when the session ends soon (`RCH-055`).
    pub near_limit: String,
}

/// One menu page before it is written. It can hold names, so it cannot be printed.
#[derive(Clone, Copy)]
pub struct Menu<'a> {
    /// The text of the page.
    pub body: &'a str,
    /// Number and label of each choice.
    pub choices: &'a [(u8, &'a str)],
    /// Whether `98` shows more.
    pub more: bool,
    /// Lines after the text: the cost, how to go on.
    pub notes: &'a [&'a str],
}

/// Writes a menu page with `0` and `00`.
///
/// # Errors
/// `MenuTooLong` for too many choices, a number that is taken or reserved, or a page that is too
/// long; `UssdNotAvailable` for a text that could forge a line or that asks for a PIN, which
/// only a page with a content may; `TextIncomplete` for an empty word.
pub fn write_menu(
    menu: &Menu<'_>,
    words: &MenuWords,
    pin: &PageWords,
) -> Result<String, ReachError> {
    let mut numbers = BTreeSet::new();
    let allowed = menu
        .choices
        .iter()
        .all(|(n, _)| (1..MORE).contains(n) && numbers.insert(*n));
    if !allowed || menu.choices.len() > MAX_CHOICES {
        return Err(ReachError::MenuTooLong);
    }
    let labels = menu.choices.iter().map(|(_, label)| *label);
    let navigation = [words.back.as_str(), &words.start, &words.more];
    if labels.chain(navigation).any(str::is_empty) {
        return Err(ReachError::TextIncomplete);
    }
    let mut lines = vec![menu.body.to_owned()];
    lines.extend(menu.notes.iter().map(|note| (*note).to_owned()));
    lines.extend(menu.choices.iter().map(|(n, label)| format!("{n} {label}")));
    if menu.more {
        lines.push(format!("{MORE} {}", words.more));
    }
    lines.push(format!("0 {}", words.back));
    lines.push(format!("00 {}", words.start));
    // A run of spaces or a wide space wraps on a small screen into what looks like a choice.
    let padded =
        |line: &String| line.contains("  ") || line.chars().any(|c| c.is_whitespace() && c != ' ');
    if !lines.iter().all(|line| is_clean(line)) || lines.iter().any(padded) {
        return Err(ReachError::UssdNotAvailable);
    }
    lines.retain(|line| !line.is_empty());
    let page = lines.join("\n");
    if asks_for_pin(&page, pin) {
        return Err(ReachError::UssdNotAvailable);
    }
    if !fits(&page) {
        return Err(ReachError::MenuTooLong);
    }
    Ok(page)
}

/// One page of a long list.
#[derive(Clone, PartialEq, Eq)]
pub struct ListPage {
    /// The text of the page.
    pub page: String,
    /// The first item of the next page.
    pub next: Option<usize>,
}

/// Writes the page of a list that starts at the item `from`: as many items as fit, numbered
/// from 1.
///
/// # Errors
/// As [`write_menu`]; `MenuTooLong` if not even one item fits.
pub fn list_page(
    body: &str,
    items: &[&str],
    from: usize,
    words: &MenuWords,
    pin: &PageWords,
) -> Result<ListPage, ReachError> {
    let rest = items.get(from..).unwrap_or_default();
    let numbered: Vec<(u8, &str)> = (1_u8..)
        .zip(rest.iter().copied())
        .take(MAX_CHOICES)
        .collect();
    let fewest = usize::from(!numbered.is_empty());
    for taken in (fewest..=numbered.len()).rev() {
        let more = taken < rest.len();
        let choices = numbered.get(..taken).unwrap_or_default();
        let menu = Menu {
            body,
            choices,
            more,
            notes: &[],
        };
        match write_menu(&menu, words, pin) {
            Ok(page) => {
                let next = more.then(|| from.saturating_add(taken));
                return Ok(ListPage { page, next });
            }
            Err(ReachError::MenuTooLong) => {}
            Err(error) => return Err(error),
        }
    }
    Err(ReachError::MenuTooLong)
}

/// The line of the first page where the operator charges for a session.
///
/// # Errors
/// `TextIncomplete` if the words have no place for the amount.
pub fn cost_note(cost: Option<&str>, words: &MenuWords) -> Result<Option<String>, ReachError> {
    cost.map(|amount| around(&words.cost, amount)).transpose()
}

/// The numbers of the choices of one menu over the releases.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Numbers {
    /// By the key of the choice.
    pub used: BTreeMap<String, u8>,
    /// Removed choices: number and day of removal.
    pub removed: BTreeMap<String, (u8, u32)>,
}

/// Takes over the numbers of a new release, on a day counted from any fixed date.
///
/// # Errors
/// `MenuTooLong` if a choice would change its number, or takes a reserved or doubled number or
/// that of another choice removed less than [`UNUSED_DAYS`] ago.
pub fn next_numbers(
    last: &Numbers,
    wanted: &BTreeMap<String, u8>,
    today: u32,
) -> Result<Numbers, ReachError> {
    let mut removed = last.removed.clone();
    removed.retain(|_, (_, day)| today.saturating_sub(*day) < UNUSED_DAYS);
    for (key, number) in &last.used {
        if !wanted.contains_key(key) {
            removed.insert(key.clone(), (*number, today));
        }
    }
    let mut seen = BTreeSet::new();
    for (key, number) in wanted {
        let own = last.used.get(key).copied();
        let own = own.or_else(|| removed.get(key).map(|(n, _)| *n));
        let held = removed
            .iter()
            .any(|(other, (n, _))| other != key && n == number);
        let changed = own.is_some_and(|own| own != *number);
        if held || changed || !(1..MORE).contains(number) || !seen.insert(*number) {
            return Err(ReachError::MenuTooLong);
        }
    }
    removed.retain(|key, _| !wanted.contains_key(key));
    Ok(Numbers {
        used: wanted.clone(),
        removed,
    })
}

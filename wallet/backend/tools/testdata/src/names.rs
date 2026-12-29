// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Names of persons in every script of §4.1, put together from invented parts.

use crate::Rng;

/// One writing system with its parts.
#[derive(Debug)]
pub struct Script {
    /// Name of the script.
    pub name: &'static str,
    /// Parts that a name is combined from.
    pub parts: &'static [&'static str],
}

/// The scripts of §4.1. Latin holds marks as one character and as combining characters.
pub const SCRIPTS: [Script; 6] = [
    Script {
        name: "Latin",
        parts: &[
            "Abo",
            "Zo\u{308}ra",
            "Qu\u{e9}l",
            "Mira",
            "Tovan",
            "N'bel",
            "O'Kari",
            "Lu-Sen",
            "Edvi",
            "Ya\u{301}na",
        ],
    },
    Script {
        name: "Ethiopic",
        parts: &["ሰላቱ", "መርዬ", "ደባኑ", "ቶፋ", "ሐጎሉ", "ለሚቱ"],
    },
    Script {
        name: "Arabic",
        parts: &["سَلْمُو", "نَبِير", "تالوف", "رُهيم", "دانوش", "ابن"],
    },
    Script {
        name: "Devanagari",
        parts: &["अविनु", "मेरालि", "तोषिन्", "कवीरू", "नलिमा", "सुरेवन"],
    },
    Script {
        name: "Cyrillic",
        parts: &["Мирел", "Тавон", "Ольдан", "Зоряй", "Кир-Бан", "Юлем"],
    },
    Script {
        name: "Han",
        parts: &["林", "沐", "禾", "明远", "安然", "子"],
    },
];

const LONGEST: usize = 200;
const PARTS: u64 = 6;

/// The name of person `index`. The first six persons cover the six scripts, the next two
/// the shortest and the longest name; then script, parts and order are chance.
pub fn person_name(rng: &mut Rng, index: u64) -> String {
    match index {
        0..=5 => combined(rng, usize::try_from(index).unwrap_or_default()),
        // Two characters, the lower bound.
        6 => "禾沐".to_owned(),
        7 => longest(rng),
        // Left-to-right and right-to-left in one name.
        8 => format!("{} {}", rng.pick(parts(0)), rng.pick(parts(2))),
        _ => {
            let script = usize::try_from(rng.below(PARTS)).unwrap_or_default();
            let mut name = combined(rng, script);
            if rng.below(16) == 0 {
                name.push(' ');
                let other = if script == 2 { 0 } else { 2 };
                let word = rng.pick(parts(other));
                if name.split(' ').count() < 7 {
                    name.push_str(word);
                }
            }
            name.trim_end().to_owned()
        }
    }
}

fn parts(script: usize) -> &'static [&'static str] {
    SCRIPTS.get(script).map_or(&[], |s| s.parts)
}

fn combined(rng: &mut Rng, script: usize) -> String {
    // At most five, so that a part of the other direction still keeps six.
    let count = rng.below(5).saturating_add(1);
    let words: Vec<&str> = (0..count).map(|_| rng.pick(parts(script))).collect();
    let name = words.join(" ");
    if name.chars().count() < 2 {
        format!("{name} {}", rng.pick(parts(script)))
    } else {
        name
    }
}

/// Six parts of 200 characters in all, with hyphens.
fn longest(rng: &mut Rng) -> String {
    let mut name = String::new();
    for part in 0..PARTS {
        if part > 0 {
            name.push(' ');
        }
        let length = if part == 5 { 35 } else { 32 };
        let mut word = String::new();
        while word.chars().count() < length {
            word.push_str(rng.pick(&["ta", "mu", "-ke", "ri", "so"]));
        }
        name.extend(word.chars().take(length));
    }
    name.chars().take(LONGEST).collect()
}

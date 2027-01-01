// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Papers that the system gives out: receipts, statements, letters, certificates, contracts and
//! posters. A module says what stands on the paper, the part `worker` draws it, and the key of
//! the module seals it (K-27).

mod form;
mod paper;

pub use form::{Field, Form, FormFault, House, Mark, Part, Shape, Words};
pub use paper::{Block, Column, Look, MOST_INPUT, Paper};

#[cfg(feature = "press")]
mod check;
#[cfg(feature = "close")]
mod closed;
#[cfg(feature = "close")]
mod cms;
#[cfg(any(feature = "press", feature = "close"))]
mod der;
#[cfg(feature = "press")]
mod press;
#[cfg(feature = "press")]
mod seal;
#[cfg(feature = "press")]
mod signed;

#[cfg(feature = "press")]
pub use check::{Checked, check};
#[cfg(feature = "close")]
pub use closed::{Closed, ClosedFault, Folder, LIST, Readers};
#[cfg(feature = "press")]
pub use press::{Press, PressFault, Workshop};
#[cfg(feature = "press")]
pub use seal::{Seal, SealFault, Sealed, sealed};

/// The paper of a form with the keys as words, to show that the form knows everything that a
/// module says. For tests only.
///
/// # Errors
/// [`FormFault`]
#[cfg(feature = "suite")]
pub fn filled(form: &Form, content: &str) -> Result<Paper, FormFault> {
    let words = |key: &str| {
        Some(match key {
            "paper.format.day" => "{year}-{month}-{day}".to_owned(),
            "paper.format.decimal" => ".".to_owned(),
            key => key.to_owned(),
        })
    };
    let house = House {
        issuer: "Example",
        colour: [0; 3],
        offset_seconds: 0,
        language: "en",
        right_to_left: false,
        words: &words,
    };
    let mark = Mark {
        address: "https://pay.example/v/1",
        short: "1",
    };
    let has_code = form.parts.iter().any(|part| matches!(part, Part::Code));
    let content = serde_json::from_str(content).map_err(|_| FormFault::Paper)?;
    let made = kit_money::Instant::from_unix_millis(0).map_err(|_| FormFault::Paper)?;
    form.fill(&content, &house, made, has_code.then_some(mark))
}

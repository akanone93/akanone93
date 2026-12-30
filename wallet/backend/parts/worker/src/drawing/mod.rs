// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Draws a [`Paper`] as a PDF that can be kept (PDF/A-2a) and read aloud (PDF/UA-1). The same
//! paper and fonts give the same bytes. A letter that no font of the program has, or a row that
//! fits on no page, refuses the whole paper: nothing is left out or replaced.

mod flow;
mod fonts;
mod picture;
mod write;

use kit_document::Paper;

/// A length or place on a page. The libraries for text and PDF take it in this form; amounts
/// arrive as finished text.
#[expect(clippy::disallowed_types, reason = "places on a page, never money")]
type Points = f32;

pub use fonts::Fonts;
pub use picture::pictured;

/// The PDF of the paper that these bytes say; nothing if it is not sound or cannot be drawn.
#[must_use]
pub fn drawn(input: &[u8], fonts: Fonts) -> Option<Vec<u8>> {
    let paper = Paper::read(input)?;
    let flow = flow::Flow::of(&paper, fonts)?;
    write::written(&paper, &flow)
}

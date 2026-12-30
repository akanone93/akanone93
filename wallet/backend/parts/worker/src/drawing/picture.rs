// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The first page of a paper as a picture, for a receipt that is shared as one.

use std::io::Cursor;
use std::sync::Arc;

use image::{ImageFormat, RgbaImage};

use super::Points;

/// Points of a page to points of the picture: a page is 1,190 wide.
const SCALE: Points = 2.0;

/// The first page of this PDF as PNG. It is called only for what this program has drawn.
#[must_use]
pub fn pictured(pdf: Vec<u8>) -> Option<Vec<u8>> {
    let pdf = hayro::hayro_syntax::Pdf::new(Arc::new(pdf)).ok()?;
    let drawn = hayro::render_pdf(
        &pdf,
        SCALE,
        hayro::hayro_interpret::InterpreterSettings::default(),
        &hayro::RenderSettings::default(),
        Some(0..=0),
    )?;
    let page = drawn.into_iter().next()?;
    let (width, height) = (u32::from(page.width()), u32::from(page.height()));
    let image = RgbaImage::from_raw(width, height, page.data_as_u8_slice().to_vec())?;
    let mut out = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .ok()?;
    Some(out)
}

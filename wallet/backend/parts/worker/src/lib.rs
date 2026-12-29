// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a file of foreign origin is, told by its content (`ARC-089`, `SCR-060`). This code
//! runs only in the program `worker`: one process for one file, without network, database or
//! file system. A form for which no approved library exists is refused.

#[expect(
    clippy::disallowed_types,
    clippy::float_arithmetic,
    reason = "places on a page in points, as the libraries for text and PDF take them; amounts arrive as finished text"
)]
mod drawing;

use std::io::Cursor;
use std::sync::Arc;

pub use drawing::{Fonts, drawn, pictured};

use calamine::{Reader as _, Xlsx};
use image::{ImageFormat, ImageReader, Limits};
use kit_sandbox::Bounds;
use kit_sandbox::quarantine::{Kind, Verdict};
use quick_xml::events::Event;

/// The largest file that the program reads.
pub const MOST_INPUT: usize = 20 << 20;
/// What the kernel gives the process that draws a paper.
pub const DRAWING: Bounds = Bounds {
    memory: 2 << 30,
    cpu_seconds: 50,
};
/// The most pixels of a picture along one side.
const MOST_SIDE: u32 = 10_000;
/// The most bytes that one picture may take when unpacked.
const MOST_UNPACKED: u64 = 256 << 20;
/// What the kernel gives the process.
pub const BOUNDS: Bounds = Bounds {
    memory: 1 << 30,
    cpu_seconds: 10,
};

fn picture(bytes: &[u8], format: ImageFormat) -> Option<u64> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::no_limits();
    limits.max_image_width = Some(MOST_SIDE);
    limits.max_image_height = Some(MOST_SIDE);
    limits.max_alloc = Some(MOST_UNPACKED);
    reader.limits(limits);
    reader.decode().ok().map(|_| 1)
}

fn document(bytes: &[u8]) -> Option<u64> {
    let pdf = hayro::hayro_syntax::Pdf::new(Arc::new(bytes.to_vec())).ok()?;
    let pages = u64::try_from(pdf.pages().len()).ok()?;
    (pages > 0).then_some(pages)
}

fn spreadsheet(bytes: &[u8]) -> Option<u64> {
    let mut book: Xlsx<_> = Xlsx::new(Cursor::new(bytes)).ok()?;
    let names = book.sheet_names();
    for name in &names {
        book.worksheet_range(name).ok()?;
    }
    u64::try_from(names.len()).ok().filter(|sheets| *sheets > 0)
}

/// One well-formed document without a type declaration, which could name outside things or
/// grow by itself.
fn message(bytes: &[u8]) -> Option<u64> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut reader = quick_xml::Reader::from_str(text);
    let (mut depth, mut roots) = (0_usize, 0_usize);
    loop {
        match reader.read_event().ok()? {
            Event::Start(_) => {
                roots = roots.checked_add(usize::from(depth == 0))?;
                depth = depth.checked_add(1)?;
            }
            Event::Empty(_) => roots = roots.checked_add(usize::from(depth == 0))?,
            Event::End(_) => depth = depth.checked_sub(1)?,
            Event::DocType(_) => return None,
            Event::Eof => break,
            _ => {}
        }
    }
    (depth == 0 && roots == 1).then_some(1)
}

/// Text with commas in which every record has the same number of fields.
fn table(bytes: &[u8]) -> Option<u64> {
    let text = std::str::from_utf8(bytes).ok()?;
    let control = |c: char| c.is_control() && !matches!(c, '\r' | '\n' | '\t');
    if text.chars().any(control) {
        return None;
    }
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(bytes);
    let mut records = 0_u64;
    for record in reader.byte_records() {
        record.ok()?;
        records = records.checked_add(1)?;
    }
    (records > 0).then_some(records)
}

/// The type that the first bytes show. A table of values has no sign of its own: it counts
/// only where the caller asks for one.
fn found(bytes: &[u8], table_wanted: bool) -> Option<Kind> {
    let start = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(Kind::Png)
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some(Kind::Jpeg)
    } else if bytes.starts_with(b"%PDF-") {
        Some(Kind::Pdf)
    } else if bytes.starts_with(b"PK\x03\x04") {
        Some(Kind::Xlsx)
    } else if start.trim_ascii_start().starts_with(b"<") {
        Some(Kind::Xml)
    } else {
        table_wanted.then_some(Kind::Csv)
    }
}

/// Reads one file completely and says what it is.
#[must_use]
pub fn inspect(bytes: &[u8], table_wanted: bool) -> Verdict {
    if bytes.len() > MOST_INPUT {
        return Verdict::Refused;
    }
    let read = found(bytes, table_wanted).and_then(|kind| {
        let pages = match kind {
            Kind::Png => picture(bytes, ImageFormat::Png),
            Kind::Jpeg => picture(bytes, ImageFormat::Jpeg),
            Kind::Pdf => document(bytes),
            Kind::Xlsx => spreadsheet(bytes),
            Kind::Xml => message(bytes),
            Kind::Csv => table(bytes),
        };
        pages.map(|pages| Verdict::Read { kind, pages })
    });
    read.unwrap_or(Verdict::Refused)
}

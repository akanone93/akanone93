// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `insight.Export`: the classified entries of up to 24 months as CSV (`INS-023`).

use aws_lc_rs::digest::{SHA256, digest};
use kit_contract::{Admitted, FileHead, FilePart, Hash, PartContent};
use kit_db::Context;

use crate::bounds::{one_more, whole};
use crate::calendar::add_months;
use crate::entries::code;
use crate::gate::require;
use crate::module::session_party;
use crate::queries::ExportRows;
use crate::rules::hex;
use crate::{ExportRequest, ExportResponse, Fault, InsightError, InsightModule, InsightState, op};

/// The bytes of one part.
const PART: usize = 1_048_576;

/// A row of `queries/export.sql`.
type Line = (
    String,
    String,
    String,
    String,
    String,
    i64,
    i16,
    String,
    Option<String>,
);

// The file is written in one pass, and the searches are those of the standard library that are
// compiled with it: a file of thousands of lines makes no text for each cell (`INS-071`).

/// Writes one cell. A text that a spreadsheet would read as a formula is written as text.
fn cell(file: &mut String, text: &str) {
    let formula = matches!(
        text.as_bytes().first(),
        Some(b'=' | b'+' | b'-' | b'@' | b'\t' | b'\r' | b'\n')
    );
    let quoted = [',', '"', '\n', '\r', ';', '\t']
        .iter()
        .any(|special| text.find(*special).is_some());
    if quoted {
        file.push('"');
    }
    if formula {
        file.push('\'');
    }
    if quoted {
        file.push_str(&text.replace('"', "\"\""));
        file.push('"');
    } else {
        file.push_str(text);
    }
}

fn line(file: &mut String, cells: &[&str]) {
    let mut first = true;
    for text in cells {
        if !first {
            file.push(',');
        }
        first = false;
        cell(file, text);
    }
    file.push_str("\r\n");
}

/// The text of the bytes, two characters at a time from a table of all pairs.
fn base64(bytes: &[u8]) -> Result<String, Fault> {
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let pairs: Vec<[u8; 2]> = DIGITS
        .iter()
        .flat_map(|a| DIGITS.iter().map(move |b| [*a, *b]))
        .collect();
    let damaged = || Fault::Damaged("file");
    let mut out = Vec::with_capacity(bytes.len().div_ceil(3).saturating_mul(4));
    let (whole, rest) = bytes.as_chunks::<3>();
    for [a, b, c] in whole {
        let word = u32::from_be_bytes([0, *a, *b, *c]);
        for half in [word >> 12, word & 0xfff] {
            let at = usize::try_from(half).map_err(|_| damaged())?;
            out.extend_from_slice(pairs.get(at).ok_or_else(damaged)?);
        }
    }
    if !rest.is_empty() {
        let mut last = [0_u8; 4];
        for (to, from) in last.iter_mut().skip(1).zip(rest) {
            *to = *from;
        }
        let word = u32::from_be_bytes(last);
        for (place, shift) in [18_u32, 12, 6, 0].into_iter().enumerate() {
            let six = usize::try_from((word >> shift) & 63).map_err(|_| damaged())?;
            let digit = DIGITS.get(six).ok_or_else(damaged)?;
            out.push(if place <= rest.len() { *digit } else { b'=' });
        }
    }
    String::from_utf8(out).map_err(|_| damaged())
}

fn part(file: &[u8], position: u32) -> Result<ExportResponse, Fault> {
    let parts = file.len().div_ceil(PART).max(1);
    let at = usize::try_from(position).map_err(|_| Fault::invalid("position"))?;
    let content = file
        .chunks(PART)
        .nth(at)
        .ok_or(Fault::invalid("position"))?;
    let damaged = || Fault::Damaged("file");
    let head = if position == 0 {
        Some(FileHead {
            kind: code("insight_export")?,
            media_type: code("text/csv")?,
            size_bytes: u64::try_from(file.len()).map_err(|_| damaged())?,
            sha256: Hash::parse(&hex(digest(&SHA256, file).as_ref())).map_err(|_| damaged())?,
        })
    } else {
        None
    };
    Ok(ExportResponse {
        part: FilePart {
            position,
            content: PartContent::parse(&base64(content)?).map_err(|_| damaged())?,
            head,
        },
        parts: u32::try_from(parts).map_err(|_| damaged())?,
    })
}

impl InsightModule {
    pub(crate) async fn file(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Export>,
        request: &ExportRequest,
    ) -> Result<ExportResponse, Fault> {
        let party = session_party(admitted)?;
        let person = party.to_string();
        let standing = self.standing("insight.Export", party).await;
        let found = self.analysis(ctx, &person).await?;
        require(&found, standing)?;
        if found.state != InsightState::Ready {
            return Err(InsightError::NotReady.into());
        }
        let months = request.months.unwrap_or(24);
        if !(1..=24).contains(&months) {
            return Err(Fault::invalid("months"));
        }
        let back = i32::try_from(months.saturating_sub(1)).map_err(|_| Fault::invalid("months"))?;
        let first = add_months(self.today()?.first_of_month(), back.saturating_neg())?;
        let first = first.to_string();
        let bound = self.settings.export_rows;
        let rows = ctx
            .read_boxed(|rx| {
                let (person, first) = (person.clone(), first.clone());
                Box::pin(async move {
                    Ok::<_, Fault>(
                        rx.all::<ExportRows>((&person, &first, one_more(bound)))
                            .await?,
                    )
                })
            })
            .await?;
        written(whole(rows, bound)?, request.position)
    }
}

/// The part of the file of these rows.
fn written(rows: Vec<Line>, position: u32) -> Result<ExportResponse, Fault> {
    // A line has about 160 bytes.
    let mut file = String::with_capacity(rows.len().saturating_add(1).saturating_mul(176));
    line(
        &mut file,
        &[
            "booked_on",
            "entry_id",
            "category",
            "direction",
            "currency",
            "amount_minor",
            "state",
            "kind",
            "receiver",
        ],
    );
    for row in rows {
        let amount = row.5.to_string();
        let state = match row.6 {
            1 => "pending",
            2 => "completed",
            _ => "failed",
        };
        let receiver = row.8.as_deref().unwrap_or_default();
        line(
            &mut file,
            &[
                &row.0, &row.1, &row.2, &row.3, &row.4, &amount, state, &row.7, receiver,
            ],
        );
    }
    part(file.as_bytes(), position)
}

#[cfg(test)]
mod tests {
    use super::{base64, cell, line};

    // Verifies: INS-023.
    #[test]
    fn a_cell_that_begins_a_formula_is_written_as_text() {
        let written = |text: &str| {
            let mut file = String::new();
            cell(&mut file, text);
            file
        };
        for start in ["=1+1", "+1", "-1", "@sum", "\tx", "\r=1"] {
            let written = written(start);
            assert!(
                written.trim_start_matches('"').starts_with('\''),
                "{written}"
            );
        }
        assert_eq!(written("=A(1,\"x\")"), "\"'=A(1,\"\"x\"\")\"");
        assert_eq!(written("food.groceries"), "food.groceries");
        let mut file = String::new();
        line(&mut file, &["a", "", "b;c"]);
        assert_eq!(file, "a,,\"b;c\"\r\n");
    }

    // Verifies: INS-023.
    #[test]
    fn a_part_is_written_in_base64_with_its_padding() {
        for (bytes, text) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
            ("date\n", "ZGF0ZQo="),
            ("\u{7ff}\u{ffff}", "37/vv78="),
        ] {
            assert_eq!(base64(bytes.as_bytes()).unwrap(), text, "{bytes:?}");
        }
    }
}

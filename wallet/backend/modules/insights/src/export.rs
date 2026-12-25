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

/// One cell. A text that a spreadsheet would read as a formula is written as text.
fn cell(text: &str) -> String {
    let formula = text.starts_with(['=', '+', '-', '@', '\t', '\r', '\n']);
    let text = if formula {
        format!("'{text}")
    } else {
        text.to_owned()
    };
    if text.contains([',', '"', '\n', '\r', ';', '\t']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

fn line(cells: &[&str]) -> String {
    let cells: Vec<String> = cells.iter().map(|text| cell(text)).collect();
    format!("{}\r\n", cells.join(","))
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut word = [0_u8; 4];
        for (to, from) in word.iter_mut().skip(1).zip(chunk) {
            *to = *from;
        }
        let word = u32::from_be_bytes(word);
        for place in 0..4_usize {
            if place <= chunk.len() {
                let shift = 18_usize.saturating_sub(place.saturating_mul(6));
                let six = usize::try_from((word >> shift) & 63).ok();
                let digit = six.and_then(|six| DIGITS.get(six)).copied();
                out.push(char::from(digit.unwrap_or(b'A')));
            } else {
                out.push('=');
            }
        }
    }
    out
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
            content: PartContent::parse(&base64(content)).map_err(|_| damaged())?,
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
        let mut file = line(&[
            "booked_on",
            "entry_id",
            "category",
            "direction",
            "currency",
            "amount_minor",
            "state",
            "kind",
            "receiver",
        ]);
        for row in whole(rows, bound)? {
            let amount = row.5.to_string();
            let state = match row.6 {
                1 => "pending",
                2 => "completed",
                _ => "failed",
            };
            let receiver = row.8.unwrap_or_default();
            file.push_str(&line(&[
                &row.0, &row.1, &row.2, &row.3, &row.4, &amount, state, &row.7, &receiver,
            ]));
        }
        part(file.as_bytes(), request.position)
    }
}

#[cfg(test)]
mod tests {
    use super::{base64, cell};

    // Verifies: INS-023.
    #[test]
    fn a_cell_that_begins_a_formula_is_written_as_text() {
        for start in ["=1+1", "+1", "-1", "@sum", "\tx", "\r=1"] {
            let written = cell(start);
            assert!(
                written.trim_start_matches('"').starts_with('\''),
                "{written}"
            );
        }
        assert_eq!(cell("=A(1,\"x\")"), "\"'=A(1,\"\"x\"\")\"");
        assert_eq!(cell("food.groceries"), "food.groceries");
        assert_eq!(base64(b"date\n"), "ZGF0ZQo=");
    }
}

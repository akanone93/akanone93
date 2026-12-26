// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The answer file of a file that has ended (BUS-043): `pain.002` for `pain001`, CSV for the
//! others, one part for each page of lines. Receivers stay masked, and no cell is a formula.

use core::fmt::Write as _;

use kit_money::{Currency, Money};
use serde_json::Value;

use crate::formats::{base64, cell};
use crate::module::said;

fn state_of(line: &Value) -> String {
    let state = said(line, "state");
    state
        .strip_prefix("BUSINESS_LINE_STATE_")
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn amount_of(line: &Value) -> (String, String) {
    let amount = line.get("amount").cloned().unwrap_or_default();
    let code = said(&amount, "currencyCode");
    let units = said(&amount, "minorUnits").parse::<i64>().ok();
    let text = Currency::parse(code)
        .ok()
        .zip(units)
        .map(|(currency, units)| Money::new(currency, units).to_decimal_text());
    (text.unwrap_or_default(), code.to_owned())
}

fn number_of(line: &Value) -> u64 {
    line.get("row").and_then(Value::as_u64).unwrap_or_default()
}

fn csv(lines: &[Value], first: bool) -> String {
    let mut out = String::new();
    if first {
        out.push_str("row,account,amount,currency,reference,state,reason\r\n");
    }
    for line in lines {
        let (amount, currency) = amount_of(line);
        let cells = [
            cell(said(line, "targetMasked")),
            cell(&amount),
            cell(&currency),
            cell(said(line, "referenceRef")),
            cell(&state_of(line)),
            cell(said(line, "reasonCode")),
        ];
        let _ = write!(out, "{},{}\r\n", number_of(line), cells.join(","));
    }
    out
}

/// The status of a transaction. A state that is not final is pending, never accepted.
fn status(state: &str) -> &'static str {
    match state {
        "completed" => "ACSC",
        "failed" | "refused" => "RJCT",
        "cancelled" | "not_sent" => "CANC",
        _ => "PDNG",
    }
}

/// The ID and codes hold no sign that XML reads: the database bounds their form.
fn pain002(file: &str, lines: &[Value], first: bool, last: bool) -> String {
    let mut out = String::new();
    if first {
        let _ = write!(
            out,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
             <Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:pain.002.001.10\">\
             <CstmrPmtStsRpt><GrpHdr><MsgId>{file}</MsgId></GrpHdr><OrgnlGrpInfAndSts>\
             <OrgnlMsgId>{file}</OrgnlMsgId><OrgnlMsgNmId>pain.001</OrgnlMsgNmId>\
             </OrgnlGrpInfAndSts><OrgnlPmtInfAndSts><OrgnlPmtInfId>{file}</OrgnlPmtInfId>"
        );
    }
    for line in lines {
        let state = state_of(line);
        let _ = write!(
            out,
            "<TxInfAndSts><OrgnlInstrId>{}</OrgnlInstrId><TxSts>{}</TxSts><StsRsnInf>\
             <AddtlInf>{state} {}</AddtlInf></StsRsnInf></TxInfAndSts>",
            number_of(line),
            status(&state),
            said(line, "reasonCode"),
        );
    }
    if last {
        out.push_str("</OrgnlPmtInfAndSts></CstmrPmtStsRpt></Document>");
    }
    out
}

/// The part for the lines after row `after`, as Base64; `more` says that others follow.
pub(crate) fn answer_part(
    format: &str,
    file: &str,
    lines: &[Value],
    after: i32,
    more: bool,
) -> String {
    let first = after == 0;
    let text = if format == "pain001" {
        pain002(file, lines, first, !more)
    } else {
        csv(lines, first)
    };
    base64(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{csv, pain002};

    // Verifies: BUS-032, BUS-043.
    #[test]
    fn every_line_is_answered_and_no_cell_is_a_formula() {
        let line = json!({ "row": 2, "targetMasked": "=1+1", "state": "BUSINESS_LINE_STATE_FAILED",
            "amount": { "currencyCode": "XAF", "minorUnits": "5" }, "reasonCode": "WLT-2000" });
        let text = csv(std::slice::from_ref(&line), true);
        assert!(text.ends_with("2,\"'=1+1\",\"5\",\"XAF\",\"\",\"failed\",\"WLT-2000\"\r\n"));
        let text = pain002("blk_a", &[line], true, true);
        assert!(text.contains("<TxSts>RJCT</TxSts>") && text.ends_with("</Document>"));
    }
}

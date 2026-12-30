// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Files: those of companies, pictures, papers, country packs and texts.

use std::fmt::Write as _;

use business::readers;
use configuration::json;
use configuration::pack::Pack;
use kit_document::Paper;
use kit_sandbox::quarantine::Verdict;
use reach::texts::TextPack;

use crate::Target;
use crate::targets::{same, told};

pub(crate) const TARGETS: &[Target] = &[
    Target {
        name: "payments-csv",
        good: payments,
        read: |file| Ok(told(readers::payments_csv(file), "")),
    },
    Target {
        name: "payments-spreadsheet",
        good: spreadsheets,
        read: |file| Ok(told(readers::payments_spreadsheet(file), "")),
    },
    Target {
        name: "payments-xml",
        good: initiations,
        read: |file| Ok(told(readers::payments_xml(file), "")),
    },
    Target {
        name: "debits-csv",
        good: debits,
        read: |file| Ok(told(readers::debits_csv(file), "")),
    },
    Target {
        name: "uploaded-file",
        good: uploads,
        read: upload,
    },
    Target {
        name: "paper",
        good: papers,
        read: paper,
    },
    Target {
        name: "country-pack",
        good: packs,
        read: pack,
    },
    Target {
        name: "text-pack",
        good: text_packs,
        read: |file| Ok(told(TextPack::read(file).is_ok(), "")),
    },
    Target {
        name: "strict-json",
        good: packs,
        read: strict,
    },
];

fn payments() -> Vec<Vec<u8>> {
    let header = "account,name,amount,currency,reference\n";
    let lines = "1000204000,Test One,12.50,ETB,salary\n1000204000,\"Test, Two\",1,ETB,\n";
    vec![format!("{header}{lines}").into_bytes()]
}

fn spreadsheets() -> Vec<Vec<u8>> {
    let other = "\u{feff}name;account;currency;amount;reference\r\n\
                 Test One;1000204000;ETB;12.50;salary\r\n;;;;\r\n";
    [payments(), vec![other.as_bytes().to_vec()]].concat()
}

fn initiations() -> Vec<Vec<u8>> {
    let transfer = "<CdtTrfTxInf><PmtId><EndToEndId>e</EndToEndId></PmtId>\
                    <Amt><InstdAmt Ccy=\"ETB\">12.50</InstdAmt></Amt>\
                    <Cdtr><Nm>Test &amp; One</Nm></Cdtr>\
                    <CdtrAcct><Id><Othr><Id>1000204000</Id></Othr></Id></CdtrAcct></CdtTrfTxInf>";
    let file = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Document xmlns=\"urn:x\"><CstmrCdtTrfInitn>\
         <GrpHdr><NbOfTxs>2</NbOfTxs><CtrlSum>25.00</CtrlSum></GrpHdr>\
         <PmtInf>{transfer}{transfer}</PmtInf></CstmrCdtTrfInitn></Document>"
    );
    vec![file.into_bytes()]
}

fn debits() -> Vec<Vec<u8>> {
    let header = "account,name,amount,currency,reference,mandate,signed\n";
    let line = "1000204000,Test One,12.50,ETB,rent,M-1,2026-01-31\n";
    vec![format!("{header}{line}").into_bytes()]
}

/// A document with one empty page.
fn pdf() -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R >>",
    ];
    let mut out = "%PDF-1.7\n".to_owned();
    for (number, object) in (1_u32..).zip(objects) {
        let _ = write!(out, "{number} 0 obj\n{object}\nendobj\n");
    }
    out.push_str("trailer\n<< /Root 1 0 R /Size 4 >>\n%%EOF\n");
    out.into_bytes()
}

fn uploads() -> Vec<Vec<u8>> {
    let mut good = payments();
    good.extend(initiations());
    good.push(pdf());
    good.push(include_bytes!("../good/one.png").to_vec());
    good.push(include_bytes!("../good/one.jpg").to_vec());
    good.push(include_bytes!("../good/one.xlsx").to_vec());
    good
}

fn upload(file: &[u8]) -> Result<String, String> {
    match worker::inspect(file, true) {
        Verdict::Read { pages: 0, .. } => Err("a file of nothing was taken".to_owned()),
        Verdict::Read { kind, pages } => Ok(told(true, &format!("{kind:?} {}", pages.min(3)))),
        Verdict::Refused => Ok(told(false, "")),
    }
}

fn papers() -> Vec<Vec<u8>> {
    let paper = r#"{"language":"en","right_to_left":false,"title":"Receipt","issuer":"Test",
        "made_at":"2026-12-01T09:15:04.120Z","look":"sheet","colour":[1,2,3],"blocks":[{"heading":"Paid"},
        {"pairs":[["Amount","12.50"]]},{"text":"Thank you"},{"table":{"columns":[{"title":"Day",
        "number":false,"share":1}],"rows":[["1"]]}},
        {"code":{"address":"https://pay.example/","short":"AB","meaning":"Receipt"}}]}"#;
    vec![paper.as_bytes().to_vec()]
}

fn paper(file: &[u8]) -> Result<String, String> {
    let Some(paper) = Paper::read(file) else {
        return Ok(told(false, ""));
    };
    if let Some(written) = paper.written() {
        same(&paper, Paper::read(&written).as_ref())?;
    }
    Ok(told(true, &paper.blocks.len().min(8).to_string()))
}

fn packs() -> Vec<Vec<u8>> {
    vec![include_bytes!("../../../../countries/xt/pack.json").to_vec()]
}

fn pack(file: &[u8]) -> Result<String, String> {
    match Pack::read(file) {
        Ok(_) => Ok(told(true, "")),
        Err(faults) if faults.is_empty() => Err("a pack is refused without a fault".to_owned()),
        Err(faults) => Ok(told(false, &faults.len().min(8).to_string())),
    }
}

fn text_packs() -> Vec<Vec<u8>> {
    let words = r#"{"secrets":["PIN"],"asks":["tell"],"negations":["never"],"draft":false}"#;
    let pack = format!(
        r#"{{"release":"1","languages":["en"],"texts":{{"a":{{"en":{{"text":"Hello {{name}}","draft":false}}}}}},"words":{{"en":{words}}}}}"#
    );
    vec![pack.into_bytes()]
}

fn strict(file: &[u8]) -> Result<String, String> {
    let Some(value) = json::parse(file) else {
        return Ok(told(false, ""));
    };
    let written = json::canonical(&value);
    same(&value, json::parse(written.as_bytes()).as_ref())?;
    Ok(told(true, ""))
}

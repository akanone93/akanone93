// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The other formats of a payment file and the correction of a line.

use core::fmt::Write as _;
use kit_contract::testing::PERSON;
use serde_json::{Value, json};

use crate::asking::refused;
use crate::files::{RIGHTS, THREE, company, sheet, upload_as};
use crate::world::{id, supplier};

fn pain(transfers: &[(&str, &str)]) -> String {
    let mut body = String::new();
    for (account, amount) in transfers {
        write!(
            body,
            "<CdtTrfTxInf><Amt><InstdAmt Ccy=\"XAF\">{amount}</InstdAmt></Amt>\
             <CdtrAcct><Id><IBAN>{account}</IBAN></Id></CdtrAcct></CdtTrfTxInf>"
        )
        .unwrap();
    }
    format!(
        "<?xml version=\"1.0\"?><Document><CstmrCdtTrfInitn><GrpHdr/><PmtInf>{body}\
         </PmtInf></CstmrCdtTrfInitn></Document>"
    )
}

// Verifies: BUS-030, BUS-031. Example: BUS-030/a.
#[tokio::test(flavor = "multi_thread")]
async fn each_format_is_read_and_a_rejected_file_names_its_rows() {
    let (world, _) = company().await;
    let xml = pain(&[("a", "100"), ("b", "200")]);
    let many = "<CdtTrfTxInf></CdtTrfTxInf>".repeat(10_001);
    let table = "Amount;Currency;Account;Name;Reference\r\n5;XAF;a;A;r\r\n";
    let ask = |text: &str, format, media| upload_as(text, format, media);
    refused(
        world
            .does("UploadFile", 1, ask(&many, "PAIN001", "application/xml"))
            .await,
        "WLT-2160",
    );
    let cases = [
        (10, xml.as_str(), "PAIN001", "text/xml", "300"),
        (20, table, "SPREADSHEET_CSV", "text/csv", "5"),
    ];
    for (key, text, format, media, total) in cases {
        let done = world
            .does("UploadFile", key, ask(text, format, media))
            .await;
        let file = done.unwrap()["fileId"].clone();
        let shown = world
            .does("CheckFile", key + 1, json!({ "fileId": file }))
            .await
            .unwrap();
        assert_eq!(shown["file"]["total"]["minorUnits"], total);
        let named = format!("BUSINESS_FILE_FORMAT_{format}");
        assert_eq!(shown["file"]["format"], named.as_str());
    }
    // The faulty rows are told again to every later call.
    let bad = sheet("a,A,1,XAF,r\n\"\na,A,1,XAF,r\nx\n");
    let done = world
        .does("UploadFile", 30, ask(&bad, "TEMPLATE_CSV", "text/csv"))
        .await
        .unwrap();
    let file = done["fileId"].as_str().unwrap().to_owned();
    for key in [31, 32] {
        refused(
            world
                .does("CheckFile", key, json!({ "fileId": file }))
                .await,
            "WLT-2162",
        );
    }
    assert_eq!(
        world.one(&format!(
            "SELECT string_agg(row_no::text, ',' ORDER BY row_no) FROM business.file_line
             WHERE file_id = '{file}'"
        )),
        "3,5"
    );
    // A file that asks for a later day than the upload is not paid earlier.
    let later = xml.replace("<PmtInf>", "<PmtInf><ReqdExctnDt>2999-01-01</ReqdExctnDt>");
    let done = world
        .does("UploadFile", 40, ask(&later, "PAIN001", "text/xml"))
        .await
        .unwrap();
    refused(
        world
            .does("CheckFile", 41, json!({ "fileId": done["fileId"] }))
            .await,
        "WLT-2162",
    );
}

fn change(file: &str, row: u32, with: &Value) -> Value {
    let mut request = json!({ "fileId": file, "row": row });
    for (key, value) in with.as_object().unwrap() {
        request[key] = value.clone();
    }
    request
}

fn units(amount: &str) -> Value {
    json!({ "currencyCode": "XAF", "minorUnits": amount })
}

// Verifies: BUS-037, BUS-012, BUS-019.
#[tokio::test(flavor = "multi_thread")]
async fn a_corrected_line_runs_its_checks_again() {
    let (world, vault) = company().await;
    world.seed(&supplier(1, "s", PERSON, "waiting_period"));
    let file = world.checked(1, THREE).await.unwrap();
    let larger = change(&file, 2, &json!({ "amount": units("200") }));
    // The same account and amount as another line is marked; here the amounts differ.
    let done = world.does("CorrectLine", 3, larger.clone()).await.unwrap();
    assert_eq!(done["line"]["amount"]["minorUnits"], "200");
    assert_eq!(done["line"]["check"], "BUSINESS_LINE_CHECK_GOOD");
    assert_eq!(world.does("CorrectLine", 3, larger).await.unwrap(), done);
    assert_eq!(world.file("total_minor", &file), "700");
    refused(world.submit(4, &file).await, "WLT-2155");
    // A new receiver who is a supplier that waits: the line cannot be paid.
    let new = change(&file, 2, &json!({ "targetId": id("xac", "s") }));
    let done = world.does("CorrectLine", 5, new).await.unwrap();
    assert_eq!(done["line"]["check"], "BUSINESS_LINE_CHECK_FAULTY");
    assert_eq!(done["line"]["checkCodes"][0], "details_differ");
    // No answer of the checks changes nothing.
    vault.said().down = true;
    let back = change(&file, 2, &json!({ "targetId": id("xac", "a") }));
    assert!(world.does("CorrectLine", 6, back.clone()).await.is_err());
    vault.said().down = false;
    let done = world.does("CorrectLine", 6, back).await.unwrap();
    assert_eq!(done["line"]["check"], "BUSINESS_LINE_CHECK_GOOD");
    let most = change(&file, 2, &json!({ "amount": units("9223372036854775807") }));
    assert_eq!(
        world.does("CorrectLine", 7, most).await,
        Err("WLT-0002".to_owned())
    );
    // Above the ceiling, without the right and outside the scope.
    let set = |rights: &str| {
        world.seed(&format!(
            "UPDATE business.member SET rights = '{rights}' WHERE party_id = '{PERSON}';"
        ));
    };
    let low = RIGHTS.replace(
        "\"allAccounts\":true",
        "\"allAccounts\":true,\"maxAmount\":{\"currencyCode\":\"XAF\",\"minorUnits\":\"300\"}",
    );
    let outside = RIGHTS.replace(
        "\"allAccounts\":true",
        &format!("\"walletScope\":[\"{}\"]", id("wal", "h")),
    );
    let over = change(&file, 2, &json!({ "amount": units("301") }));
    for (key, rights) in [(8, &*low), (9, "[]"), (10, &*outside)] {
        set(rights);
        refused(
            world.does("CorrectLine", key, over.clone()).await,
            "WLT-2150",
        );
    }
    set(RIGHTS);
    assert_eq!(world.file("total_minor", &file), "700");
}

// Verifies: BUS-037. What the module role writes past the functions is refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_line_is_not_changed_past_the_functions() {
    let (world, _) = company().await;
    let file = world.checked(1, THREE).await.unwrap();
    let change = format!("UPDATE business.file_line SET amount_minor = 1 WHERE file_id = '{file}'");
    assert!(world.as_module(&change).unwrap_err().contains("42501"));
    let gone = format!(
        "SELECT business.correct_line('{}', '{file}', 2, '{{\"codes\":[]}}', 7)",
        id("biz", "h")
    );
    assert!(world.as_module(&gone).unwrap().ends_with("\nNOT_FOUND"));
}

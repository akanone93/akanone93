// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module shows: batches with their lines and as a file, statements with their second
//! delivery, and the differences of connected mode.

use kit_contract::{Caller, Wire};
use serde_json::json;
use settlement::*;

use crate::far::{ACCOUNT_1000, BANK, DAY, crossing, entry, statement};
use crate::world::{World, admitted, line};

async fn exported(
    world: &World,
    id: &str,
    part: Option<u32>,
) -> Result<ExportBatchResponse, String> {
    exported_as(world, id, "SETTLEMENT_FILE_FORMAT_CSV", part).await
}

async fn exported_as(
    world: &World,
    id: &str,
    format: &str,
    part: Option<u32>,
) -> Result<ExportBatchResponse, String> {
    let mut request = json!({"batchId": id, "format": format});
    if let Some(part) = part {
        request["part"] = json!(part);
    }
    let request = ExportBatchRequest::accept(request).unwrap();
    let staff = admitted::<op::ExportBatch>(Caller::Staff, 1);
    let mut context = world.context();
    let file = world
        .module
        .export_batch(&mut context, &staff, request)
        .await;
    file.map_err(|no| format!("{no:?}"))
}

// Verifies: STL-035 (P), STL-036 (I).
#[tokio::test]
async fn the_lines_add_up_and_the_file_holds_no_formula() {
    let world = World::agreed(100, 0).await;
    let mut lines: Vec<Line> = (1..=2500)
        .map(|seq| line(seq, 10_000 + seq, seq % 7, 0))
        .collect();
    for line in &mut lines {
        "K7QM-4T2X-9PW".clone_into(&mut line.reference);
    }
    lines[0].order_reference = Some("-1-1".to_owned());
    lines[1].order_reference = Some("a-b".to_owned());
    lines[2].kind = SettlementLineKind::Chargeback;
    (lines[2].gross, lines[2].fee, lines[2].net) = (-500, 0, -500);
    lines[2].relates_to = Some(lines[0].movement_id.clone());
    world.parts.state().lines = lines;
    let id = world.cut().await.unwrap();
    let staff = admitted::<op::GetBatch>(Caller::Staff, 1);
    let (mut net, mut token, mut back) = (0, None::<String>, 0);
    loop {
        let mut request = json!({"batchId": id, "pageSize": 700});
        if let Some(token) = &token {
            request["pageToken"] = json!(token);
        }
        let request = GetBatchRequest::accept(request).unwrap();
        let mut context = world.context();
        let page = world
            .module
            .get_batch(&mut context, &staff, request)
            .await
            .unwrap();
        net += page.lines.iter().map(|l| l.net.minor_units()).sum::<i64>();
        back += page.lines.iter().filter(|l| l.relates_to.is_some()).count();
        token = page.next_page_token.map(|t| t.as_str().to_owned());
        if token.is_none() {
            assert_eq!(net, page.batch.payout.minor_units());
            break;
        }
    }
    // The chargeback names the payment that it takes back.
    assert_eq!(back, 1);
    let first = exported(&world, &id, None).await.unwrap();
    assert!(first.parts > 1);
    let mut bytes = Vec::new();
    for part in 1..=first.parts {
        let file = exported(&world, &id, Some(part)).await.unwrap();
        assert_eq!(
            (&file.file_hash, file.parts),
            (&first.file_hash, first.parts)
        );
        bytes.extend(plain(file.content.as_str()));
    }
    let hash = world.ask(&format!(
        "SELECT encode(sha256('\\x{}'), 'hex')",
        hex(&bytes)
    ));
    assert_eq!(hash, first.file_hash.to_string());
    let text = String::from_utf8(bytes).unwrap();
    assert_eq!(text.lines().count(), 2501);
    assert!(text.contains(",\"'-1-1\",") && text.contains(",\"a-b\","));
    assert!(exported(&world, &id, Some(first.parts + 1)).await.is_err());
    // The page is made from every line, each of them known to the form.
    let page = exported_as(&world, &id, "SETTLEMENT_FILE_FORMAT_PDF", None).await;
    assert_eq!(page.unwrap().content.as_str(), "cGFnZQ==");
    let past = exported_as(&world, &id, "SETTLEMENT_FILE_FORMAT_PDF", Some(2)).await;
    assert!(past.is_err());
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut text, b| {
        write!(text, "{b:02x}").unwrap();
        text
    })
}

/// Base64 without padding or with it, read by hand.
fn plain(text: &str) -> Vec<u8> {
    let letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut bits, mut size, mut out) = (0_u32, 0, Vec::new());
    for letter in text.chars().filter(|c| *c != '=') {
        bits = (bits << 6) | u32::try_from(letters.find(letter).unwrap()).unwrap();
        size += 6;
        if size >= 8 {
            size -= 8;
            out.push(u8::try_from((bits >> size) & 0xff).unwrap());
        }
    }
    out
}

// Verifies: STL-055 (S), STL-055 (R).
#[tokio::test]
async fn a_statement_says_whether_the_watch_gets_its_own_copy() {
    for watched in [false, true] {
        let world = World::new().await;
        let (mut head, lines) = statement(0, vec![entry(1, "A", 10)]);
        head.by_file = true;
        world.parts.state().far.statements = vec![(head, lines)];
        world.parts.state().far.watched = watched;
        let wanted = Wanted {
            source: BANK.to_owned(),
            account_id: ACCOUNT_1000.to_owned(),
            kind: "account_statement".to_owned(),
            business_date: DAY.to_owned(),
            file_ref: None,
        };
        let mut context = world.context();
        world
            .module
            .take_statement(&mut context, &wanted)
            .await
            .unwrap();
        let staff = admitted::<op::ListStatements>(Caller::Staff, 1);
        let request = ListStatementsRequest::accept(json!({"source": BANK})).unwrap();
        let list = world
            .module
            .list_statements(&mut context, &staff, request)
            .await
            .unwrap();
        // That it passed this cell is no second delivery.
        assert_eq!(list.statements[0].delivered_to_watch, watched);
    }
}

// Verifies: STL-067 (I).
#[tokio::test]
async fn connected_mode_tells_mirror_and_transit_apart() {
    for (profile, kind) in [
        (Profile::Mirror, "mirror_differs"),
        (Profile::Transit, "transit_differs"),
    ] {
        let world = World::new().await;
        let mut same = (entry(1, "", 500), crossing("", 500));
        (same.0.request_key, same.1.request_key) = (Some("K".to_owned()), Some("K".to_owned()));
        {
            let far = &mut world.parts.state().far;
            (far.day.profile, far.day.rules, far.day.booked) = (profile, vec![1, 5], false);
            far.statements = vec![statement(0, vec![same.0, entry(2, "", 40)])];
            far.crossings = vec![same.1, crossing("", -60)];
        }
        let mut context = world.context();
        world.module.compare(&mut context, BANK, DAY).await.unwrap();
        let found = "SELECT string_agg(kind || ' ' || amount, ',' ORDER BY amount) \
                     FROM settlement.exception";
        assert_eq!(world.ask(found), format!("{kind} 40,{kind} 60"));
        assert_eq!(world.ask("SELECT count(*) FROM settlement.posting"), "0");
    }
}

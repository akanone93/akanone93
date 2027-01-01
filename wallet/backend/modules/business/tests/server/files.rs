// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Payment files: upload, check, approval as one content, execution and what is refused.

use core::fmt::Write as _;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use aws_lc_rs::digest::{SHA256, digest};
use business::{BusinessLineState, Secrets};
use core::panic::Location;
use kit_contract::testing::{COMPANY, OTHER_PERSON, PERSON};
use kit_contract::{
    ActingFor, Approval, Approved, Assurance, Body, Call, Caller, Channel, Code, Device, EntityRef,
    Hash, Principal, Session, Strength, UuidText,
};
use kit_flow::{Boundaries, Boundary, Watch};
use kit_ids::{ApprovalId, CellId, DeviceId, Instant, SessionId};
use serde_json::{Value, json};

use crate::asking::party;
use crate::asking::refused;
use crate::files_vault::Vault;
use crate::world::{World, caller, id, member, operation};

/// This person approves the order of a file with an approval of its own.
pub(crate) async fn approves(world: &World, person: &str, key: u32, order: &str) {
    let hash = "0".repeat(64);
    let call = proven(person, key, "DecideApproval", &hash);
    let request = json!({ "orderId": order, "contentVersion": 1, "contentHash": hash,
        "decision": "BUSINESS_DECISION_APPROVE" });
    let answer = world
        .call(&call, "DecideApproval", Body::new(request))
        .await;
    assert!(answer.is_ok(), "the vote of {key} was refused");
}

/// A call of this person with an approval of a file for this content.
#[expect(
    clippy::disallowed_methods,
    reason = "as the request layer would prove it"
)]
pub(crate) fn proven(person: &str, key: u32, name: &str, content: &str) -> Call {
    let hash = Hash::parse(content).unwrap();
    let approval = ApprovalId::parse(&format!("apr_01jv000000e00800000000{key:04}")).unwrap();
    let act = Code::parse("payment_file").unwrap();
    let approval = Approved::proven(approval, Strength::Approve, act, hash.clone());
    let session = SessionId::parse("ses_01jv000000e00800000000000e").unwrap();
    let session = Session::proven(session, party(person), hash);
    let device = Device {
        id: DeviceId::parse("dev_01jv000000e00800000000000d").unwrap(),
        assurance: Assurance::Al3,
    };
    let rights = operation(name).of_others();
    let rights = rights.map(|name| Code::parse(name).unwrap());
    let at_cell = CellId::parse("cel_01jv000000e00800000000000c").unwrap();
    let principal = Principal::person(
        at_cell,
        Channel::App,
        Caller::Business,
        session,
        Some(approval),
    )
    .unwrap()
    .on_device(device)
    .acting(ActingFor::proven(
        EntityRef::parse(COMPANY).unwrap(),
        rights,
    ));
    let deadline = Instant::parse("2027-01-01T00:00:00.000Z").unwrap();
    let nonce = format!("00000000-0000-4000-8000-{key:012}");
    Call::new(principal, deadline).with_key(UuidText::parse(&nonce).unwrap())
}

/// Both others approve, which is what an account without rules asks for.
pub(crate) async fn both_approve(world: &World, key: u32, order: &str) {
    approves(world, OTHER_PERSON, key, order).await;
    approves(world, &id("pty", "h"), key + 1, order).await;
}

/// Stops once at each boundary that it has not yet seen.
#[derive(Default)]
pub(crate) struct Once(Mutex<BTreeSet<String>>);

impl Watch for Once {
    fn reached(&self, at: Boundary, place: &'static Location<'static>) {
        let new = self.0.lock().unwrap().insert(format!("{at:?} {place}"));
        assert!(!new, "stop");
    }
}

pub(crate) const RIGHTS: &str = r#"[{"service":"BUSINESS_RIGHT_SERVICE_FILES","actions":["BUSINESS_ACTION_VIEW","BUSINESS_ACTION_CREATE","BUSINESS_ACTION_APPROVE"],"allAccounts":true}]"#;

/// Company `a` with three users who hold the rights of payment files.
pub(crate) async fn company() -> (World, Arc<Vault>) {
    let mut world = World::pair().await;
    world.seed(&member("a", &id("pty", "h"), "active", true));
    world.seed(&format!("UPDATE business.member SET rights = '{RIGHTS}';"));
    let vault = Arc::new(Vault::default());
    let keys = Arc::new(Secrets::new(&[1; 32], &[2; 32]).unwrap());
    world.module = world.module.with_files(vault.clone(), keys);
    (world, vault)
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut all = [0_u8; 4];
        all[1..=chunk.len()].copy_from_slice(chunk);
        let number = u32::from_be_bytes(all);
        for place in 0..4 {
            if place <= chunk.len() {
                out.push(char::from(
                    SIGNS[usize::try_from((number >> (18 - 6 * place)) & 63).unwrap()],
                ));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The upload of a whole file in another format.
pub(crate) fn upload_as(text: &str, format: &str, media: &str) -> Value {
    let mut sent = upload(text, None);
    sent["format"] = json!(format!("BUSINESS_FILE_FORMAT_{format}"));
    sent["part"]["head"]["mediaType"] = json!(media);
    sent
}

pub(crate) fn upload(text: &str, part: Option<(u32, &[u8])>) -> Value {
    let hash = digest(&SHA256, text.as_bytes());
    let hash = hash.as_ref().iter().fold(String::new(), |mut all, b| {
        write!(all, "{b:02x}").unwrap();
        all
    });
    let (position, bytes) = part.unwrap_or((0, text.as_bytes()));
    let mut sent = json!({ "position": position, "content": base64(bytes) });
    if position == 0 {
        sent["head"] = json!({ "kind": "csv", "mediaType": "text/csv",
            "sizeBytes": text.len().to_string(), "sha256": hash });
    }
    json!({ "part": sent, "kind": "BUSINESS_FILE_KIND_SUPPLIERS",
        "format": "BUSINESS_FILE_FORMAT_TEMPLATE_CSV", "sourceWallet": id("wal", "a") })
}

pub(crate) fn sheet(lines: &str) -> String {
    format!("account,name,amount,currency,reference\n{lines}")
}

pub(crate) const THREE: &str = "a,A,100,XAF,r\nb,B,200,XAF,r\nc,=C,300,XAF,r\n";

impl World {
    /// Uploads the lines and checks them; the ID of the file.
    pub(crate) async fn checked(&self, key: u32, lines: &str) -> Result<String, String> {
        let done = self
            .does("UploadFile", key, upload(&sheet(lines), None))
            .await?;
        let file = done["fileId"].as_str().unwrap().to_owned();
        self.does("CheckFile", key + 1, json!({ "fileId": file }))
            .await?;
        Ok(file)
    }

    pub(crate) async fn submit(&self, key: u32, file: &str) -> Result<Value, String> {
        let ask = caller("SubmitFile").showing(&[Approval::Approve]);
        self.ask(&ask, "SubmitFile", key, json!({ "fileId": file }))
            .await
    }

    pub(crate) fn file(&self, column: &str, file: &str) -> String {
        self.one(&format!(
            "SELECT {column} FROM business.file WHERE id = '{file}'"
        ))
    }

    pub(crate) fn lines(&self, file: &str) -> String {
        self.one(&format!(
            "SELECT string_agg(state, ',' ORDER BY row_no) FROM business.file_line
             WHERE file_id = '{file}'"
        ))
    }
}

// Verifies: BUS-030, BUS-031, BUS-039. Example: BUS-030/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_upload_is_bounded_checked_and_refused_as_a_whole() {
    let (world, vault) = company().await;
    let many = "a,A,1,XAF,r\n".repeat(10_001);
    refused(
        world
            .does("UploadFile", 1, upload(&sheet(&many), None))
            .await,
        "WLT-2160",
    );
    assert_eq!(world.one("SELECT count(*) FROM business.upload"), "0");
    // In two parts under one key; the same part again changes nothing.
    let text = sheet(THREE);
    let (first, rest) = text.as_bytes().split_at(50);
    for _ in 0..2 {
        let done = world
            .does("UploadFile", 2, upload(&text, Some((0, first))))
            .await;
        assert_ne!(done.unwrap()["complete"], true);
    }
    refused(
        world
            .does("UploadFile", 2, upload(&text, Some((0, b"other"))))
            .await
            .map(|_| Value::Null),
        "WLT-0007",
    );
    let done = world
        .does("UploadFile", 3, upload(&sheet(THREE), None))
        .await
        .unwrap();
    let again = world
        .does("UploadFile", 3, upload(&sheet(THREE), None))
        .await
        .unwrap();
    assert_eq!(done, again);
    let whole = world
        .does("UploadFile", 2, upload(&text, Some((1, rest))))
        .await;
    assert_eq!(whole.unwrap()["complete"], true);
    let file = done["fileId"].as_str().unwrap().to_owned();
    // No answer of the check is no yes.
    vault.said().down = true;
    assert!(
        world
            .does("CheckFile", 4, json!({ "fileId": file }))
            .await
            .is_err()
    );
    assert_eq!(world.file("state", &file), "uploaded");
    vault.said().down = false;
    vault.said().silent_names = true;
    let shown = world
        .does("CheckFile", 4, json!({ "fileId": file }))
        .await
        .unwrap();
    assert_eq!(shown["file"]["number"], 3);
    assert_eq!(shown["file"]["warnings"], 3);
    assert_eq!(shown["file"]["total"]["minorUnits"], "600");
    assert_eq!(shown["file"]["feeTotal"]["minorUnits"], "2");
    assert_eq!(
        world.one(
            "SELECT count(*) FROM business.upload_part WHERE sealed IS NOT NULL AND key LIKE '%03'"
        ),
        "0"
    );
    let lines = world
        .does("GetFile", 5, json!({ "fileId": file }))
        .await
        .unwrap();
    assert_eq!(lines["lines"][0]["check"], "BUSINESS_LINE_CHECK_WARNING");
    assert_eq!(lines["lines"][0]["checkCodes"][0], "name_unavailable");
    vault.said().infected = true;
    let other = world
        .does("UploadFile", 6, upload(&sheet(THREE), None))
        .await
        .unwrap();
    refused(
        world
            .does("CheckFile", 7, json!({ "fileId": other["fileId"] }))
            .await,
        "WLT-2161",
    );
    vault.said().infected = false;
    let bad = world
        .does("UploadFile", 8, upload("name\n", None))
        .await
        .unwrap();
    refused(
        world
            .does("CheckFile", 9, json!({ "fileId": bad["fileId"] }))
            .await,
        "WLT-2162",
    );
}

/// Lines that are all different and good.
fn lines_of(count: u32) -> String {
    (1..=count).fold(String::new(), |mut all, nth| {
        writeln!(all, "a{nth},A,{nth},XAF,salary {nth}").unwrap();
        all
    })
}

// Verifies: BUS-030, BUS-031 (S, F). Fault: F-49.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_is_cut_off_is_refused_as_a_whole() {
    let (world, vault) = company().await;
    let whole = sheet(&lines_of(6_000));
    let begin = whole.match_indices('\n').nth(4_999).unwrap().0 + 1;
    // Cut on the way: it never becomes a file, whatever is asked of it.
    let sent = upload(&whole, Some((0, &whole.as_bytes()[..begin + 4])));
    match world.does("UploadFile", 1, sent).await {
        Ok(told) => assert_ne!(told["complete"], true, "{told}"),
        Err(code) => assert!(code.contains("WLT-0"), "{code}"),
    }
    // Cut before it was sent, in the account, the name, the amount and the currency.
    let line = whole[begin..].split('\n').next().unwrap();
    let ends = [
        1,
        3,
        line.find(",A,").unwrap() + 2,
        line.find(",XAF").unwrap() - 1,
    ];
    for (key, end) in (10..).step_by(10).zip(ends) {
        let cut = &whole[..begin + end];
        let sent = world.does("UploadFile", key, upload(cut, None)).await;
        let file = sent.unwrap()["fileId"].as_str().unwrap().to_owned();
        refused(
            world
                .does("CheckFile", key + 1, json!({ "fileId": file }))
                .await,
            "WLT-2162",
        );
        assert!(world.submit(key + 2, &file).await.is_err());
    }
    assert_eq!(world.one("SELECT count(*) FROM business.orders"), "0");
    assert_eq!(vault.said().submits, 0);
}

// Verifies: BUS-035, BUS-036, BUS-037, BUS-040, BUS-043. Example: BUS-036/a. Fault: F-49.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_is_approved_as_one_and_every_line_is_paid_once() {
    let (world, vault) = company().await;
    let twice = "a,A,100,XAF,r\na,A,100,XAF,r\nb,B,x,XAF,r\n";
    let file = world.checked(1, twice).await.unwrap();
    let shown = world
        .does("GetFile", 3, json!({ "fileId": file }))
        .await
        .unwrap();
    assert_eq!(shown["lines"][1]["checkCodes"][0], "duplicate_in_file");
    refused(world.submit(4, &file).await, "WLT-2164");
    let out = json!({ "fileId": file, "row": 4, "leaveOut": true,
        "noteRef": "nte_01jv000000e00800000000000a" });
    world.does("CorrectLine", 5, out.clone()).await.unwrap();
    // The price is gone with the change: nothing is approved before the next check.
    refused(world.submit(6, &file).await, "WLT-2155");
    world
        .does("CheckFile", 7, json!({ "fileId": file }))
        .await
        .unwrap();
    // Two submissions at once make one order.
    let (one, two) = tokio::join!(world.submit(8, &file), world.submit(20, &file));
    assert_eq!(one.is_ok(), two.is_err(), "{one:?} {two:?}");
    assert_eq!(world.one("SELECT count(*) FROM business.orders"), "1");
    let (key, sent) = match one {
        Ok(sent) => (8, sent),
        Err(_) => (20, two.unwrap()),
    };
    assert_eq!(world.submit(key, &file).await.unwrap(), sent);
    let order = sent["orderId"].as_str().unwrap().to_owned();
    refused(world.does("CorrectLine", 9, out).await, "WLT-2154");
    let change = format!("UPDATE business.file SET total_minor = 1 WHERE id = '{file}'");
    assert!(world.as_module(&change).unwrap_err().contains("42501"));
    let same = world
        .checked(10, "a,A,100,XAF,r\na,A,100,XAF,r\n")
        .await
        .unwrap();
    refused(world.submit(12, &same).await, "WLT-2163");
    // The creator does not approve; two others do, and the container leaves once.
    approves(&world, OTHER_PERSON, 13, &order).await;
    assert_eq!(vault.said().submits, 0);
    approves(&world, &id("pty", "h"), 14, &order).await;
    assert_eq!(world.file("state", &file), "executing");
    assert_eq!(world.lines(&file), "sending,sending,not_sent");
    assert_eq!(vault.said().containers.len(), 1);
    let mut context = world.context();
    let module = world.module.clone();
    module.run_orders(&mut context).await.unwrap();
    assert_eq!(vault.said().submits, 1);
    let movement = |end: &str| id("mov", end);
    for (row, state, end) in [
        (2, BusinessLineState::Completed, "a"),
        (2, BusinessLineState::Failed, "a"),
        (3, BusinessLineState::Failed, "b"),
    ] {
        module
            .line_reported(&mut context, &file, row, state, &movement(end), None)
            .await
            .unwrap();
    }
    assert_eq!(world.lines(&file), "completed,failed,not_sent");
    assert_eq!(world.file("state", &file), "finished");
    assert_eq!(world.one("SELECT result FROM business.orders"), "partly");
}

// Verifies: BUS-041, BUS-042. Example: BUS-042/a.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_leaves_that_differs_or_is_not_covered() {
    let (world, vault) = company().await;
    let file = world.checked(1, THREE).await.unwrap();
    let order = world.submit(3, &file).await.unwrap()["orderId"]
        .as_str()
        .unwrap()
        .to_owned();
    vault.said().poor = true;
    both_approve(&world, 4, &order).await;
    assert_eq!(world.file("state", &file), "scheduled");
    assert_eq!(vault.said().submits, 0);
    vault.said().poor = false;
    vault.said().dearer = true;
    let mut context = world.context();
    world.module.run_orders(&mut context).await.unwrap();
    assert_eq!(world.file("state", &file), "checked");
    assert_eq!(vault.said().submits, 0);
    assert_eq!(world.order_state(&order), "draft");
    assert_eq!(
        world.one("SELECT count(*) FROM business.vote WHERE NOT discarded"),
        "0"
    );
}

// Verifies: BUS-040. Approvals for another wallet do not send the file, also not from inside.
#[tokio::test(flavor = "multi_thread")]
async fn an_order_of_another_wallet_never_sends_a_file() {
    let (world, vault) = company().await;
    let file = world.checked(1, THREE).await.unwrap();
    let sent = world.submit(3, &file).await.unwrap();
    let order = sent["orderId"].as_str().unwrap().to_owned();
    vault.said().poor = true;
    both_approve(&world, 4, &order).await;
    let start = format!("SELECT business.start_release('{order}', current_date) IS NOT NULL");
    assert!(world.as_module(&start).unwrap().ends_with("\nt"));
    let own = world.one("SELECT wallet_id FROM business.orders");
    let wallet = |to: &str| world.seed(&format!("UPDATE business.orders SET wallet_id = '{to}';"));
    wallet(&id("wal", "z"));
    let begin = format!("SELECT business.begin_send('{file}')");
    let refusal = world.as_module(&begin).unwrap_err();
    assert!(refusal.contains("approvals are missing"), "{refusal}");
    wallet(&own);
    assert!(world.as_module(&begin).unwrap().ends_with("\nt"));
}

// Verifies: BUS-040. Example: BUS-040/a.
#[tokio::test(flavor = "multi_thread")]
#[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
async fn a_stop_at_every_step_and_a_missing_answer_send_one_container() {
    let (world, vault) = company().await;
    let mut stopped = world.clone();
    let watch = Arc::new(Once::default());
    stopped.module = world.module.clone().watched_by(Boundaries::watched(watch));
    let ask = |name: &'static str, key: u32, request: Value| {
        let stopped = stopped.clone();
        async move {
            for _ in 0..40 {
                let (world, request) = (stopped.clone(), request.clone());
                let done = tokio::spawn(async move {
                    if name == "SubmitFile" {
                        world.submit(key, request["fileId"].as_str().unwrap()).await
                    } else {
                        world.does(name, key, request).await
                    }
                });
                if let Ok(done) = done.await {
                    return done.unwrap();
                }
            }
            panic!("{name} never ends");
        }
    };
    let done = ask("UploadFile", 1, upload(&sheet(THREE), None)).await;
    let file = done["fileId"].clone();
    ask("CheckFile", 2, json!({ "fileId": file })).await;
    let sent = ask("SubmitFile", 3, json!({ "fileId": file })).await;
    let file = file.as_str().unwrap().to_owned();
    assert_eq!(world.one("SELECT count(*) FROM business.file"), "1");
    assert_eq!(world.one("SELECT count(*) FROM business.orders"), "1");
    let order = sent["orderId"].as_str().unwrap().to_owned();
    approves(&world, OTHER_PERSON, 4, &order).await;
    // Nobody answers the submission of the container.
    vault.said().down = true;
    approves(&world, &id("pty", "h"), 5, &order).await;
    vault.said().down = false;
    for _ in 0..40 {
        let world = stopped.clone();
        let own = world.clone();
        let run = tokio::spawn(async move {
            let mut context = own.context();
            own.module.run_orders(&mut context).await.unwrap();
        });
        if run.await.is_ok() && world.one("SELECT handed FROM business.orders") == "t" {
            break;
        }
    }
    assert_eq!(world.file("state", &file), "executing");
    assert_eq!(world.lines(&file), "sending,sending,sending");
    assert_eq!(vault.said().containers.len(), 1);
}

// Verifies: BUS-012, BUS-019.
#[tokio::test(flavor = "multi_thread")]
async fn files_keep_to_the_right_the_accounts_and_the_ceiling() {
    let (world, _) = company().await;
    let file = world.checked(1, THREE).await.unwrap();
    let set = |rights: &str| {
        world.seed(&format!(
            "UPDATE business.member SET rights = '{rights}' WHERE party_id = '{PERSON}';"
        ));
    };
    let outside = RIGHTS.replace(
        "\"allAccounts\":true",
        &format!("\"walletScope\":[\"{}\"]", id("wal", "h")),
    );
    let low = RIGHTS.replace(
        "\"allAccounts\":true",
        "\"allAccounts\":true,\"maxAmount\":{\"currencyCode\":\"XAF\",\"minorUnits\":\"299\"}",
    );
    let calls = [
        ("CheckFile", json!({ "fileId": file })),
        (
            "CorrectLine",
            json!({ "fileId": file, "row": 2, "leaveOut": true,
            "noteRef": "nte_01jv000000e00800000000000a" }),
        ),
    ];
    let mut key = 10;
    for (rights, upload_too) in [("[]", true), (&*outside, true), (&*low, false)] {
        set(rights);
        for (name, request) in &calls {
            key += 1;
            refused(world.does(name, key, request.clone()).await, "WLT-2150");
        }
        key += 1;
        refused(world.submit(key, &file).await, "WLT-2150");
        key += 1;
        let done = world
            .does("UploadFile", key, upload(&sheet(THREE), None))
            .await;
        assert_eq!(done.is_err(), upload_too);
        if rights != low {
            key += 1;
            assert!(
                world
                    .does("GetFile", key, json!({ "fileId": file }))
                    .await
                    .is_err()
                    || world.does("ListFiles", key, json!({})).await.unwrap()["files"] == json!([])
            );
        }
    }
    assert_eq!(world.file("state", &file), "checked");
}

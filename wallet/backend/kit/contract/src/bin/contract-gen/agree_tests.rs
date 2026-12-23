// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What is refused in a `.proto` file, alone and beside its document.

#![allow(clippy::unwrap_used)]

use std::path::Path;

use kit_contract::Value;
use serde_json::json;

use crate::{document, image};

const MAP: &str = "| [Notes](modules/notes.md) | `NOT` | `note` | Notes | — | 1 |";

const FILE: &str = "\
| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `note.Write` | `customer`, `staff` | Keep a note | `approve`, `permission` |

| Permission | Allows | Operations |
|---|---|---|
| `note.note.write` | Write | `note.Write` |
";

/// The image of a module with one operation, three messages, one code list and one event.
fn sample() -> Value {
    let text =
        |name: &str| json!({ "name": name, "type": "TYPE_STRING", "label": "LABEL_OPTIONAL" });
    let place = |path: &[usize], comment: &str| json!({ "path": path, "leadingComments": comment });
    let state = json!({ "name": "state", "type": "TYPE_ENUM", "typeName": ".wallet.v1.NoteState" });
    let main = json!({
        "name": "wallet/v1/notes.proto",
        "messageType": [
            { "name": "NoteServiceWriteRequest", "field": [text("wallet_id"), state] },
            { "name": "NoteServiceWriteResponse", "field": [] },
            { "name": "NoteAuthor", "field": [text("name")] },
        ],
        "enumType": [{ "name": "NoteState", "value": [
            { "name": "NOTE_STATE_UNSPECIFIED" }, { "name": "NOTE_STATE_OPEN" },
        ] }],
        "service": [{ "name": "NoteService", "method": [{
            "name": "Write",
            "inputType": ".wallet.v1.NoteServiceWriteRequest",
            "outputType": ".wallet.v1.NoteServiceWriteResponse",
            "options": { "[wallet.v1.declaration]": {
                "permission": "note.note.write", "right": "", "feature": "",
                "assurance": "ASSURANCE_LEVEL_AL2", "approval": "APPROVAL_REQUIREMENT_REQUIRED",
                "steps": ["write"],
            } },
        }] }],
        "sourceCodeInfo": { "location": [
            place(&[4, 0], "Request."), place(&[4, 0, 2, 0], "The wallet. Type: wal_."),
            place(&[4, 0, 2, 1], "The state."), place(&[4, 1], "Answer."),
            place(&[4, 2], "Author."), place(&[4, 2, 2, 0], "Name. Type: personal."),
            place(&[5, 0], "States."), place(&[5, 0, 2, 1], "Open."),
            place(&[6, 0], "Notes."), place(&[6, 0, 2, 0], "Writes."),
        ] },
    });
    let events = json!({
        "name": "wallet/v1/notes_events.proto",
        "messageType": [{ "name": "NoteWritten", "field": [text("wallet_id")] }],
        "sourceCodeInfo": { "location": [
            place(&[4, 0], "Written."), place(&[4, 0, 2, 0], "The wallet. Type: wal_."),
        ] },
    });
    json!({ "file": [main, events] })
}

/// The fault that the sample gives with one value replaced, or removed for `null`.
fn fault(place: &str, value: Value) -> String {
    let mut image = sample();
    *image.pointer_mut(place).unwrap() = value;
    image::read(&image.to_string()).unwrap_err()
}

// Verifies: DLV-004.
#[test]
fn an_interface_becomes_plain_types() {
    let found = image::read(&sample().to_string()).unwrap();
    let [one] = found.as_slice() else {
        unreachable!("one interface");
    };
    assert_eq!(
        (one.module.as_str(), one.service.as_str()),
        ("notes", "NoteService")
    );
    let request = one.messages.first().unwrap();
    assert_eq!(request.name, "WriteRequest");
    let kinds: Vec<&str> = request.fields.iter().map(|f| f.kind.as_str()).collect();
    assert_eq!(kinds, ["kit_ids::WalletId", "super::NoteState"]);
    assert_eq!(request.fields.first().unwrap().about, "The wallet.");
    let code = one.codes.first().unwrap().values.first().unwrap();
    assert_eq!(
        (code.0.as_str(), code.1.as_str()),
        ("NOTE_STATE_OPEN", "open")
    );
}

// Verifies: DLV-004.
#[test]
fn what_has_no_plain_type_is_refused() {
    let first = "/file/0/messageType/0/field/0";
    let comment = "/file/0/sourceCodeInfo/location/1/leadingComments";
    let method = "/file/0/service/0/method/0";
    let declared = format!("{method}/options/[wallet.v1.declaration]");
    for (place, value, wanted) in [
        (
            format!("{first}/type"),
            json!("TYPE_DOUBLE"),
            "TYPE_DOUBLE has no plain type",
        ),
        (
            format!("{first}/type"),
            json!("TYPE_BYTES"),
            "TYPE_BYTES has no plain type",
        ),
        (
            comment.to_owned(),
            json!("The wallet."),
            "a text needs \"Type:\"",
        ),
        (
            comment.to_owned(),
            json!("The wallet. Type: thing."),
            "unknown type \"thing\"",
        ),
        (
            comment.to_owned(),
            json!("The wallet. Type: xyz_."),
            "unknown type \"xyz_\"",
        ),
        (comment.to_owned(), json!(""), "a comment is missing"),
        (
            "/file/0/messageType/0/field/1/typeName".to_owned(),
            json!(".wallet.v1.Other"),
            "neither of this module",
        ),
        (
            "/file/0/messageType/0/nestedType".to_owned(),
            json!([{}]),
            "inner types",
        ),
        (
            format!("{method}/inputType"),
            json!(".wallet.v1.Money"),
            "needs the message",
        ),
        (format!("{declared}/right"), Value::Null, "lacks right"),
        (
            format!("{declared}/assurance"),
            json!("ASSURANCE_LEVEL_UNSPECIFIED"),
            "lacks assurance",
        ),
        (
            format!("{declared}/approval"),
            Value::Null,
            "lacks approval",
        ),
        (format!("{method}/options"), json!({}), "no declaration"),
    ] {
        let mut image = sample();
        image["file"][0]["messageType"][0]["nestedType"] = json!([]);
        *image.pointer_mut(&place).unwrap() = value;
        let found = image::read(&image.to_string()).unwrap_err();
        assert!(found.contains(wanted), "{place}: {found}");
    }
    assert!(image::read("{}").is_err());
    let events = fault("/file/1/messageType/0/field/0/type", json!("TYPE_BYTES"));
    assert!(events.contains("notes_events.proto"), "{events}");
}

// Verifies: ARC-070.
#[test]
fn an_event_with_personal_data_is_refused_however_deep() {
    let direct = "/file/1/sourceCodeInfo/location/1/leadingComments";
    let found = fault(direct, json!("The name. Type: personal."));
    assert_eq!(
        found,
        "NoteWritten.wallet_id: an event never holds personal data"
    );
    let author = json!({
        "name": "author", "type": "TYPE_MESSAGE", "typeName": ".wallet.v1.NoteAuthor",
        "label": "LABEL_REPEATED",
    });
    let found = fault("/file/1/messageType/0/field/0", author);
    assert_eq!(
        found,
        "NoteWritten.author: an event never holds personal data"
    );
}

/// What the comparison finds for this document and image. No sample exists, so the event of
/// the image is left out.
fn findings(text: &str, place: &str, value: Value) -> String {
    let mut image = sample();
    image["file"].as_array_mut().unwrap().truncate(1);
    *image.pointer_mut(place).unwrap() = value;
    let interfaces = image::read(&image.to_string()).unwrap();
    let document = document::read("notes", "notes.md", text, MAP).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let result = super::check(root, &document, interfaces.first().unwrap());
    result.err().unwrap_or_default()
}

// Verifies: DLV-004, ARC-036.
#[test]
fn every_difference_to_the_document_is_found() {
    let method = "/file/0/service/0/method/0";
    let declared = |member: &str| format!("{method}/options/[wallet.v1.declaration]/{member}");
    let same = json!("note.note.write");
    assert_eq!(findings(FILE, &declared("permission"), same.clone()), "");
    for (place, value, wanted) in [
        (
            "permission",
            json!("note.note.read"),
            "permission \"note.note.read\" instead of",
        ),
        ("right", json!("pay"), "right \"pay\" instead of []"),
        (
            "approval",
            json!("APPROVAL_REQUIREMENT_NONE"),
            "the declared approval differs",
        ),
        ("steps", json!([]), "what is approved needs its steps"),
        ("steps", json!(["Write it"]), "lower snake_case"),
    ] {
        let found = findings(FILE, &declared(place), value);
        assert!(found.contains(wanted), "{place}: {found}");
    }
    for (from, to, wanted) in [
        (
            "| `note.Write` | `customer`",
            "| `note.Write`, `Read` | `customer`",
            "operation Read is missing",
        ),
        (
            "| `note.Write` | `customer`",
            "| `note.Read` | `customer`",
            "operation Write is not in",
        ),
        ("| `note.Write` |\n", "| — |\n", "no permission opens it"),
    ] {
        assert!(FILE.contains(from), "{from}");
        let text = FILE.replace(from, to);
        let value = if to == "| — |\n" {
            json!("")
        } else {
            same.clone()
        };
        let found = findings(&text, &declared("permission"), value);
        assert!(found.contains(wanted), "{to}: {found}");
    }
    let events = format!(
        "{FILE}\n| Event | When | Content |\n|---|---|---|\n| `note.written` | Always | ID |\n"
    );
    let found = findings(&events, &declared("permission"), same);
    assert!(found.contains("event NoteWritten is missing"), "{found}");
    assert!(
        found.contains("samples/notes/written.json: one sample"),
        "{found}"
    );
}

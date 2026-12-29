// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What is refused in a `.proto` file, alone and beside its document.

#![allow(clippy::unwrap_used)]

use std::path::Path;

use kit_contract::Value;
use serde_json::json;

use crate::map::Map;
use crate::{document, image};

const MAP: &str = "\
| Module | Prefix | Package | May call | Step |
|---|---|---|---|---|
| [Notes](modules/notes.md) | `NOT` | `note` | — | 1 |
| [Cards](modules/cards.md) | `CRD` | `card` | notes | 1 |
";

const FILE: &str = "\
| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `note.Write` | `customer`, `staff` | Keep a note | `approve`, `permission` |

| Permission | Allows | Operations |
|---|---|---|
| `wallet.note.write` | Write | `note.Write` |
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
            { "name": "NoteServiceWriteRequest", "nestedType": [], "field": [text("wallet_id"), state] },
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
                "permission": ["wallet.note.write"], "feature": "",
                "assurance": "ASSURANCE_LEVEL_AL2", "approval": "APPROVAL_REQUIREMENT_REQUIRED",
                "effect": "EFFECT_WRITES", "steps": ["write"], "act": ["change:note:text"],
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
        (format!("{declared}/feature"), Value::Null, "lacks feature"),
        (format!("{declared}/effect"), Value::Null, "lacks effect"),
        (
            format!("{declared}/permission"),
            json!([""]),
            "leave permission out",
        ),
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
    let files = image.pointer_mut("/file").and_then(Value::as_array_mut);
    files.unwrap().truncate(1);
    let (parent, name) = place.rsplit_once('/').unwrap();
    let parent = image.pointer_mut(parent).unwrap();
    parent
        .as_object_mut()
        .unwrap()
        .insert(name.to_owned(), value);
    let interfaces = image::read(&image.to_string()).unwrap();
    let map = Map::read(MAP).unwrap();
    let document = document::read("notes", "notes.md", text, &map).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let result = super::check(root, &document, interfaces.first().unwrap());
    result.err().unwrap_or_default()
}

// Verifies: DLV-004, ARC-036.
#[test]
fn every_difference_to_the_document_is_found() {
    let method = "/file/0/service/0/method/0";
    let declared = |member: &str| format!("{method}/options/[wallet.v1.declaration]/{member}");
    let same = json!(["wallet.note.write"]);
    assert_eq!(findings(FILE, &declared("permission"), same.clone()), "");
    for (place, value, wanted) in [
        (
            "permission",
            json!(["wallet.note.read"]),
            "permission {\"wallet.note.read\"} instead of {\"wallet.note.write\"}",
        ),
        ("permission", json!([]), "permission {} instead of"),
        (
            "permission",
            json!(["wallet.note.write", "wallet.note.write"]),
            "instead of",
        ),
        ("act", json!([]), "so it needs its act"),
        (
            "confirmation",
            json!("name"),
            "only an operation that modules",
        ),
        ("effect", json!("EFFECT_READS"), "reads has no steps"),
        (
            "approval",
            json!("APPROVAL_REQUIREMENT_NONE"),
            "the approval is None instead of Required",
        ),
        ("steps", json!([]), "changes something needs its steps"),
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
            json!([])
        } else {
            same.clone()
        };
        let found = findings(&text, &declared("permission"), value);
        assert!(found.contains(wanted), "{to}: {found}");
    }
    let company = FILE.replace("| `customer`, `staff` |", "| `business`, `staff` |")
        + "\n| Right | Allows | Operations |\n|---|---|---|\n| `company.pay` | Pay | `note.Write` |\n";
    let found = findings(&company, &declared("permission"), same.clone());
    assert!(
        found.contains("instead of {\"company.pay\", \"wallet.note.write\"}"),
        "{found}"
    );
    let both = json!(["wallet.note.write", "company.pay"]);
    assert_eq!(findings(&company, &declared("permission"), both), "");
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

/// The document of an operation that only modules call, which hand a confirmation on.
const HANDED: &str = "\
| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `note.Write` | `system` (`cards`) | Keep a note | `approve` |
";

// Verifies: ARC-036, ARC-091.
#[test]
fn a_confirmation_is_handed_on_only_in_a_field_of_its_type() {
    let method = "/file/0/service/0/method/0/options";
    let declaration = |confirmation: &str| {
        json!({ "[wallet.v1.declaration]": {
            "feature": "", "assurance": "ASSURANCE_LEVEL_AL0", "effect": "EFFECT_WRITES",
            "approval": "APPROVAL_REQUIREMENT_REQUIRED", "steps": ["write"],
            "act": ["mandate"], "confirmation": confirmation,
        } })
    };
    for name in ["", "state", "other"] {
        let found = findings(HANDED, method, declaration(name));
        assert!(
            found.contains("which has the type Confirmation"),
            "{name}: {found}"
        );
    }
    let mut image = sample();
    *image.pointer_mut(method).unwrap() = declaration("state");
    let state = image.pointer_mut("/file/0/messageType/0/field/1/typeName");
    *state.unwrap() = json!(".wallet.v1.Confirmation");
    let interfaces = image::read(&image.to_string()).unwrap();
    let interface = interfaces.first().unwrap();
    let document = document::read("notes", "n.md", HANDED, &Map::read(MAP).unwrap()).unwrap();
    let operation = document.operations.first().unwrap();
    let request = interface.messages.first();
    let own = interface.methods.first().unwrap();
    assert_eq!(
        super::method(&document, operation, own, request),
        Vec::<String>::new()
    );
}

// Verifies: DLV-004.
#[test]
fn a_heavier_approval_by_content_is_declared_as_such() {
    let text = FILE.replace(
        "`approve`, `permission`",
        "`session`, `approve` above, `permission`",
    );
    let approval = "/file/0/service/0/method/0/options/[wallet.v1.declaration]/approval";
    let required = json!("APPROVAL_REQUIREMENT_REQUIRED");
    let found = findings(&text, approval, required);
    assert!(found.contains("Required instead of ByContent"), "{found}");
    let by_content = json!("APPROVAL_REQUIREMENT_BY_CONTENT");
    assert_eq!(findings(&text, approval, by_content), "");
}

// Verifies: DLV-004, PTY-106.
#[test]
fn a_comment_gives_the_form_of_a_text_and_the_length_of_a_list() {
    let comment = "/file/0/sourceCodeInfo/location/1/leadingComments";
    let label = "/file/0/messageType/0/field/0/label";
    let read = |about: &str| {
        let mut image = sample();
        *image.pointer_mut(comment).unwrap() = json!(about);
        *image.pointer_mut(label).unwrap() = json!("LABEL_REPEATED");
        let found = image::read(&image.to_string())?;
        let field = found
            .first()
            .unwrap()
            .messages
            .first()
            .unwrap()
            .fields
            .first();
        let field = field.unwrap();
        Ok::<_, String>((field.kind.clone(), field.most))
    };
    for (about, kind, most) in [
        ("Notes. Type: personal text.", "PersonalNote", None),
        ("Cards. Type: masked.", "Masked", None),
        ("Hashes. At most 2000. Type: hash.", "Hash", Some(2000)),
    ] {
        assert_eq!(
            read(about),
            Ok((format!("Vec<kit_contract::{kind}>"), most))
        );
    }
    let fault = read("Hashes. At most a few. Type: hash.").unwrap_err();
    assert!(fault.contains("is no number of entries"), "{fault}");
}

// Verifies: ARC-036.
#[test]
fn a_widening_name_is_one_of_the_table_that_does_not_admit() {
    let map = Map::read(MAP).unwrap();
    let file = format!("{FILE}| `wallet.note.all` | See all | The same for every record |\n");
    let document = document::read("notes", "notes.md", &file, &map).unwrap();
    let widened = |names: &[&str]| {
        let mut image = sample();
        let declared = "/file/0/service/0/method/0/options/[wallet.v1.declaration]";
        image.pointer_mut(declared).unwrap()["widens"] = json!(names);
        let interfaces = image::read(&image.to_string()).unwrap();
        let interface = interfaces.first().unwrap();
        let method = interface.methods.first().unwrap();
        let operation = document.operations.first().unwrap();
        super::widened(&document, operation, method)
    };
    assert_eq!(widened(&["wallet.note.all"]), None);
    for names in [
        &["wallet.note.none"][..],
        &["wallet.note.write"],
        &["wallet.note.all", "wallet.note.all"],
    ] {
        assert!(widened(names).is_some(), "{names:?}");
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The archive only adds, and an entry continues exactly one chain.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    missing_docs,
    reason = "a failed step stops the test; the test knows the shape of its data; test programs have no public interface"
)]

use wallet_verify::{Archive, Entry, Fault, Folder, start};

// Verifies: SAF-001.
#[test]
fn what_is_stored_is_not_replaced_and_no_name_leaves_the_folder() {
    let folder = Folder(std::env::temp_dir().join(format!("verify-{}", std::process::id())));
    folder.put("records.engine.i1", 1, b"first").unwrap();
    assert_eq!(folder.put("records.engine.i1", 1, b"first"), Ok(()));
    assert_eq!(
        folder.put("records.engine.i1", 1, b"other"),
        Err(Fault::Twice)
    );
    assert_eq!(
        folder.get("records.engine.i1", 1).unwrap().unwrap(),
        b"first"
    );
    for stream in ["..", ".hidden", "a/b", ""] {
        assert_eq!(folder.put(stream, 1, b"x"), Err(Fault::Form), "{stream}");
    }
}

// Verifies: SAF-024.
#[test]
fn a_missing_repeated_or_foreign_entry_does_not_follow() {
    let one = Entry::after((0, start()), "a".into()).unwrap();
    let head = (1, one.hash().unwrap());
    let two = Entry::after(head, "b".into()).unwrap();
    assert_eq!(two.follows(head), Ok(()));
    assert_eq!(two.follows((0, start())), Err(Fault::Missing));
    assert_eq!(one.follows(head), Err(Fault::Twice));
    let foreign = Entry::after((1, start()), "b".into()).unwrap();
    assert_eq!(foreign.follows(head), Err(Fault::Broken));
    let written = two.write().unwrap();
    assert!(Entry::read(written.as_bytes()).unwrap() == two);
    assert_eq!(Entry::read(b"{}").map(drop), Err(Fault::Form));
}

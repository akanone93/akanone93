// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The reader as a real process: pictures, documents and files that attack it.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::format_collect,
    clippy::format_push_string,
    clippy::unnecessary_wraps,
    clippy::type_complexity,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "a failed step stops the test; the test knows the shape of its data; small fixed numbers, and an overflow stops the test; short test texts are built; short test texts are built; helpers have the signature of their caller; the table of cases is written in place; the values are small and fixed; the test reads its surroundings and starts programs; the test starts programs and keeps its own state"
)]

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use kit_sandbox::quarantine::{Kind, Verdict};
use kit_sandbox::{ChildLimits, HandFault, hand};

fn ask(file: &[u8], wanted: &[&str]) -> Result<Verdict, HandFault> {
    let limits = ChildLimits {
        input: worker::MOST_INPUT,
        output: 64,
        time: Duration::from_secs(20),
    };
    let program = Path::new(env!("CARGO_BIN_EXE_worker"));
    hand(program, wanted, file, limits).map(|line| Verdict::of(&line).unwrap())
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let picture = image::DynamicImage::new_luma8(width, height);
    let mut at = std::io::Cursor::new(&mut out);
    picture.write_to(&mut at, image::ImageFormat::Png).unwrap();
    out
}

/// A document with this many empty pages.
fn pdf(pages: usize) -> Vec<u8> {
    let kids: String = (0..pages).map(|i| format!("{} 0 R ", i + 3)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {pages} >>"),
    ];
    objects.extend((0..pages).map(|_| "<< /Type /Page /Parent 2 0 R >>".to_owned()));
    let mut out = "%PDF-1.7\n".to_owned();
    for (number, object) in objects.iter().enumerate() {
        out += &format!("{} 0 obj\n{object}\nendobj\n", number + 1);
    }
    out += &format!(
        "trailer\n<< /Root 1 0 R /Size {} >>\n%%EOF\n",
        objects.len() + 1
    );
    out.into_bytes()
}

fn read(kind: Kind, pages: u64) -> Result<Verdict, HandFault> {
    Ok(Verdict::Read { kind, pages })
}

const REFUSED: Result<Verdict, HandFault> = Ok(Verdict::Refused);

// Verifies: ARC-089, SCR-060.
// Example: SCR-060/a.
#[test]
fn a_file_is_told_by_its_content_and_everything_else_is_refused() {
    let picture = png(8, 8);
    let cases: &[(&str, &[u8], &[&str], Result<Verdict, HandFault>)] = &[
        ("png", &picture, &[], read(Kind::Png, 1)),
        ("pdf", &pdf(3), &[], read(Kind::Pdf, 3)),
        ("xml", b"<a><b/></a>", &[], read(Kind::Xml, 1)),
        ("csv", b"a,b\n1,2\n", &["csv"], read(Kind::Csv, 2)),
        ("csv not asked", b"a,b\n", &[], REFUSED),
        ("program", b"\x7fELF\x02\x01\x01\0\0\0", &["csv"], REFUSED),
        ("script", b"#!/bin/sh\x00", &["csv"], REFUSED),
        ("torn picture", &picture[..picture.len() / 2], &[], REFUSED),
        ("torn document", b"%PDF-1.7\n1 0 obj", &[], REFUSED),
        ("zip", b"PK\x03\x04 not a book", &[], REFUSED),
        (
            "type declared",
            b"<!DOCTYPE a [<!ENTITY b \"c\">]><a>&b;</a>",
            &[],
            REFUSED,
        ),
        ("open element", b"<a><b></b>", &[], REFUSED),
        ("ragged", b"a,b\n1\n", &["csv"], REFUSED),
        ("empty", b"", &[], REFUSED),
    ];
    for (case, file, wanted, expected) in cases {
        assert_eq!(&ask(file, wanted), expected, "{case}");
    }
}

// Verifies: ARC-089.
// Example: ARC-089/a.
#[test]
fn a_file_that_grows_without_end_does_not_grow() {
    // Headers that promise far more than the bytes hold.
    let mut huge = png(8, 8);
    huge[16..24].copy_from_slice(&[0, 1, 0x86, 0xa0, 0, 1, 0x86, 0xa0]);
    assert_eq!(ask(&huge, &[]), REFUSED);
    // Whole, but larger when unpacked than one picture may be.
    assert_eq!(ask(&png(10_001, 1), &[]), REFUSED);
    let too_large = vec![b'<'; worker::MOST_INPUT + 1];
    assert_eq!(ask(&too_large, &[]), Err(HandFault::TooLarge));
    // Nesting that would overflow a reader that calls itself.
    let deep = [&b"%PDF-1.7\n1 0 obj\n"[..], &vec![b'['; 1 << 20]].concat();
    let found = ask(&deep, &[]);
    assert!(
        matches!(found, REFUSED | Err(HandFault::Ended(_))),
        "{found:?}"
    );
}

// Verifies: ARC-089.
#[test]
fn two_files_do_not_see_each_other_and_the_reader_opens_nothing() {
    std::thread::scope(|scope| {
        let first = scope.spawn(|| ask(&pdf(1), &[]));
        let second = scope.spawn(|| ask(&pdf(2), &[]));
        assert_eq!(first.join().unwrap(), read(Kind::Pdf, 1));
        assert_eq!(second.join().unwrap(), read(Kind::Pdf, 2));
    });
    // A name of a file as argument is no more than a word: the file is never opened.
    let out = Command::new(env!("CARGO_BIN_EXE_worker"))
        .arg("/etc/passwd")
        .output()
        .unwrap();
    assert_eq!(out.stdout, b"refused");
}

// Verifies: ARC-001.
#[test]
fn the_program_holds_only_the_crates_of_its_list() {
    let out = Command::new(env!("CARGO"))
        .args([
            "tree", "-p", "worker", "-e", "normal", "--prefix", "none", "--format", "{lib}",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let mut found: Vec<&str> = text
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    found.sort_unstable();
    found.dedup();
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../registers/parts/worker.crates"
    );
    let listed = std::fs::read_to_string(path).unwrap_or_default();
    let listed: Vec<&str> = listed
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    assert_eq!(found, listed, "the list {path} differs");
    for database_or_network in ["tokio", "tokio_postgres", "kit_db", "rustls", "hyper"] {
        assert!(
            !found.contains(&database_or_network),
            "{database_or_network}"
        );
    }
}

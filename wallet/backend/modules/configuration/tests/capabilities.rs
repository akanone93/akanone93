// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Owners of switches and the build of a brand.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::collections::BTreeMap;

use configuration::brand::build;
use configuration::checks::{Documents, owners_and_fonts};
use serde_json::json;

// Verifies: CFG-070, QLT-055, CFG-080.
#[test]
fn a_switch_without_owner_or_end_and_a_foreign_font_are_findings() {
    let mut documents = Documents::new();
    let features = json!({"features": {
        "a": {"on": true}, "b": {"on": true, "owner": "ops"},
        "c": {"on": true, "owner": "ops", "setting": true},
        "d": {"on": true, "owner": "ops", "removeBy": "2027-01-01"}}});
    documents.insert(("features".to_owned(), "default".to_owned()), features);
    documents.insert(
        ("brand".to_owned(), "default".to_owned()),
        json!({"fonts": ["Other"]}),
    );
    let mut found = Vec::new();
    owners_and_fonts(&documents, &mut found);
    let places: Vec<_> = found.iter().map(|f| f.place.as_str()).collect();
    assert_eq!(
        places,
        [
            "brand.default.fonts",
            "features.default.a",
            "features.default.b"
        ]
    );
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes
}

// Verifies: CFG-082.
#[test]
fn the_build_is_reproducible_and_lists_every_fault() {
    let brand = json!({"names": {"en": "A"},
        "light": [{"text": "#000000", "background": "#ffffff"}],
        "dark": [{"text": "#ffffff", "background": "#000000"}],
        "logo": {"square": "s.png", "wide": "w.png", "monochrome": "m.png"},
        "fonts": ["Inter"], "appIcon": "i.png", "store": {"en": "text"},
        "support": {"mail": "help"}, "imprint": "A"});
    let mut assets: BTreeMap<String, Vec<u8>> = [
        ("s.png", png(1024, 1024)),
        ("w.png", png(1024, 256)),
        ("m.png", png(1024, 1024)),
        ("i.png", png(1024, 1024)),
    ]
    .map(|(n, b)| (n.to_owned(), b))
    .into();
    let package = build(&brand, &assets).unwrap();
    assert_eq!(build(&brand, &assets).unwrap(), package);
    assert_eq!(package.files.len(), 5);
    assets.remove("w.png");
    assets.insert("i.png".to_owned(), png(512, 512));
    let faults = build(&brand, &assets).unwrap_err();
    assert_eq!(faults, ["w.png:missing", "i.png:not_a_png_of_1024x1024"]);
}

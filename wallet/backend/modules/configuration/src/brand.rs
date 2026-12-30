// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the build of the host app takes from a brand document (CFG-080, 082). The same input
//! gives the same package: no clock, no environment, one order.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::contrast::too_faint;
use crate::schema::{faults, schema};
use crate::sign::hash_hex;

/// `config.allowedFonts`: the delivered list of fonts with a licence for apps.
pub const ALLOWED_FONTS: &[&str] = &["Inter", "Noto Sans", "Noto Sans Ethiopic", "Roboto"];

/// Every asset of the document with its width and height in pixels.
const ASSETS: &[(&str, u32, u32)] = &[
    ("/logo/square", 1024, 1024),
    ("/logo/wide", 1024, 256),
    ("/logo/monochrome", 1024, 1024),
    ("/appIcon", 1024, 1024),
];

/// What a person does before the package goes to the institution's own store accounts.
pub const CHECKLIST: &[&str] = &[
    "store account of the institution",
    "signing key of the institution",
    "store texts read",
    "screenshots",
    "privacy declaration of the store",
    "support contacts answered",
    "legal imprint read",
];

/// The package of a build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    /// The files by name: the document and its assets.
    pub files: BTreeMap<String, Vec<u8>>,
    /// The digest over names and contents.
    pub digest: String,
}

/// Fonts of a brand that are not on the delivered list.
pub(crate) fn foreign_fonts(brand: &Value) -> Vec<&str> {
    let fonts = brand.get("fonts").and_then(Value::as_array);
    let names = fonts.into_iter().flatten().filter_map(Value::as_str);
    names.filter(|f| !ALLOWED_FONTS.contains(f)).collect()
}

/// Width and height from the header of a PNG; nothing for another file.
fn size(png: &[u8]) -> Option<(u32, u32)> {
    let rest = png.strip_prefix(b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR")?;
    let (width, rest) = rest.split_first_chunk::<4>()?;
    let (height, _) = rest.split_first_chunk::<4>()?;
    Some((u32::from_be_bytes(*width), u32::from_be_bytes(*height)))
}

/// Turns one brand document and its assets into the package.
///
/// # Errors
/// Every fault, as `asset:fault` or a path of the document (`WLT-1566`).
pub fn build(brand: &Value, assets: &BTreeMap<String, Vec<u8>>) -> Result<Package, Vec<String>> {
    let mut found = match schema("brand") {
        Some(schema) => faults(&schema, brand),
        None => vec!["schema".to_owned()],
    };
    found.extend(foreign_fonts(brand).iter().map(|f| format!("font:{f}")));
    for theme in ["light", "dark"] {
        let pairs = brand.get(theme).and_then(Value::as_array);
        for (place, pair) in pairs.into_iter().flatten().enumerate() {
            if too_faint(pair) {
                found.push(format!("contrast:{theme}.{place}"));
            }
        }
    }
    let mut files = BTreeMap::new();
    for (path, width, height) in ASSETS {
        let Some(name) = brand.pointer(path).and_then(Value::as_str) else {
            found.push(format!("{path}:not_named"));
            continue;
        };
        match assets.get(name) {
            None => found.push(format!("{name}:missing")),
            Some(bytes) if size(bytes) != Some((*width, *height)) => {
                found.push(format!("{name}:not_a_png_of_{width}x{height}"));
            }
            Some(bytes) => {
                files.insert(name.to_owned(), bytes.clone());
            }
        }
    }
    if !found.is_empty() {
        return Err(found);
    }
    files.insert(
        "brand.json".to_owned(),
        crate::json::canonical(brand).into_bytes(),
    );
    let lines: Vec<String> = files
        .iter()
        .map(|(name, bytes)| format!("{} {name}", hash_hex(bytes)))
        .collect();
    Ok(Package {
        digest: hash_hex(lines.join("\n").as_bytes()),
        files,
    })
}

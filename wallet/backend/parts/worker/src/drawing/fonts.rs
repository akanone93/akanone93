// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The fonts of the program. They are read before the process gives up the file system; fonts of
//! the machine are never looked at.

use std::borrow::Cow;
use std::fs;
use std::path::Path;

use parley::fontique::{Blob, Collection, CollectionOptions, SourceCache};
use parley::style::{
    FontFamily, FontFamilyName, FontWeight, LineHeight, OverflowWrap, StyleProperty,
};
use parley::{BaseDirection, FontContext, Layout, LayoutContext};

use super::Points;

/// The most bytes of all font files.
const MOST_FONTS: u64 = 64 << 20;

/// The fonts, in the order in which they are tried for a letter.
pub struct Fonts {
    context: FontContext,
    shaping: LayoutContext<()>,
    families: Vec<String>,
}

/// How a text is set.
#[derive(Clone, Copy)]
pub(crate) struct Face {
    pub(crate) size: Points,
    pub(crate) bold: bool,
    pub(crate) direction: BaseDirection,
}

impl Fonts {
    /// Every font file of this folder, in the order of the file names.
    #[must_use]
    pub fn read(folder: &Path) -> Option<Self> {
        let mut paths = Vec::new();
        for entry in fs::read_dir(folder).ok()? {
            let path = entry.ok()?.path();
            let ending = path.extension().and_then(|e| e.to_str());
            if matches!(ending, Some("ttf" | "otf")) {
                paths.push(path);
            }
        }
        paths.sort();
        let mut most = MOST_FONTS;
        let mut files = Vec::new();
        for path in paths {
            most = most.checked_sub(fs::metadata(&path).ok()?.len())?;
            files.push(fs::read(path).ok()?);
        }
        Self::of(files)
    }

    fn of(files: Vec<Vec<u8>>) -> Option<Self> {
        let options = CollectionOptions {
            shared: false,
            system_fonts: false,
        };
        let mut collection = Collection::new(options);
        let mut families: Vec<String> = Vec::new();
        for file in files {
            for (family, _) in collection.register_fonts(Blob::from(file), None) {
                let name = collection.family_name(family)?.to_owned();
                if !families.contains(&name) {
                    families.push(name);
                }
            }
        }
        (!families.is_empty()).then(|| Self {
            context: FontContext {
                collection,
                source_cache: SourceCache::default(),
            },
            shaping: LayoutContext::new(),
            families,
        })
    }

    /// The text in lines of at most this width; nothing if a letter of it is in no font.
    pub(crate) fn set(&mut self, text: &str, face: Face, width: Points) -> Option<Layout<()>> {
        let stack: Vec<FontFamilyName<'_>> = self
            .families
            .iter()
            .map(|name| FontFamilyName::Named(Cow::Borrowed(name)))
            .collect();
        let mut builder = self
            .shaping
            .ranged_builder(&mut self.context, text, 1.0, false);
        builder.set_base_direction(face.direction);
        builder.push_default(StyleProperty::FontFamily(FontFamily::List(Cow::Owned(
            stack,
        ))));
        builder.push_default(StyleProperty::FontSize(face.size));
        builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(1.4)));
        // A long word breaks rather than run over the next column.
        builder.push_default(StyleProperty::OverflowWrap(OverflowWrap::Anywhere));
        let weight = if face.bold { 700.0 } else { 400.0 };
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(weight)));
        let mut layout = builder.build(text);
        layout.break_all_lines(Some(width));
        let missing = layout.lines().any(|line| {
            line.runs().any(|run| {
                run.visual_clusters()
                    .any(|cluster| cluster.glyphs().any(|glyph| glyph.id == 0))
            })
        });
        (!missing).then_some(layout)
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Fonts made by the test: every letter is a box, but each has a glyph of its own. So the test
//! needs no file of somebody else, and a missing letter is a missing letter.

/// The letters of a font: from and to.
pub(crate) type Range = (u16, u16);

fn be16(values: &[u16]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect()
}

fn be32(values: &[u32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect()
}

fn short(value: usize) -> u16 {
    u16::try_from(value).unwrap()
}

fn long(value: usize) -> u32 {
    u32::try_from(value).unwrap()
}

/// Glyph 1 is the space; the letters follow in their order.
fn letters((from, to): Range) -> u16 {
    to - from + 1
}

fn cmap(range: Range) -> Vec<u8> {
    let mut out = be16(&[0, 1, 3, 10]);
    out.extend(be32(&[12]));
    out.extend(be16(&[12, 0]));
    let (from, to) = range;
    let groups = [[0x20, 0x20, 1], [u32::from(from), u32::from(to), 2]];
    out.extend(be32(&[16 + 12 * 2, 0, 2]));
    out.extend(groups.iter().flat_map(|group| be32(group)));
    out
}

fn names(family: &str, bold: bool) -> Vec<u8> {
    let style = if bold { "Bold" } else { "Regular" };
    let full = format!("{family} {style}");
    let post = full.replace(' ', "-");
    let texts = [(1, family), (2, style), (4, &*full), (6, &*post)];
    let mut out = be16(&[0, short(texts.len()), short(6 + 12 * texts.len())]);
    let mut storage = Vec::new();
    for (id, text) in texts {
        let text = be16(&text.encode_utf16().collect::<Vec<_>>());
        out.extend(be16(&[
            3,
            1,
            0x409,
            id,
            short(text.len()),
            short(storage.len()),
        ]));
        storage.extend(text);
    }
    out.extend(storage);
    out
}

fn os2(range: Range, bold: bool) -> Vec<u8> {
    let (weight, selection) = if bold { (700, 0x20) } else { (400, 0x40) };
    let mut out = be16(&[4, 600, weight, 5, 0]);
    out.extend(be16(&[650, 600, 0, 75, 650, 600, 0, 350, 50, 300, 0]));
    out.extend([0; 10]);
    out.extend(be32(&[0, 0, 0, 0]));
    out.extend(*b"TEST");
    out.extend(be16(&[
        selection, 0x20, range.1, 800, 65_336, 200, 1000, 200,
    ]));
    out.extend(be32(&[1, 0]));
    out.extend(be16(&[500, 700, 0, 0x20, 1]));
    out
}

/// A TrueType file with a box for each letter of the range, and the space.
pub(crate) fn font(family: &str, bold: bool, range: Range) -> Vec<u8> {
    let glyphs = letters(range) + 2;
    let mut outline = be16(&[1, 50, 0, 550, 700, 3, 0]);
    outline.extend([1, 1, 1, 1]);
    outline.extend(be16(&[50, 500, 0, 65_036, 0, 0, 700, 0]));
    let size = long(outline.len());
    let mut places = vec![0, size, size];
    places.extend((1..=u32::from(letters(range))).map(|n| size * (n + 1)));
    let glyf = outline.repeat(usize::from(letters(range)) + 1);
    let mut head = be32(&[0x1_0000, 0x1_0000, 0, 0x5f0f_3cf5]);
    head.extend(be16(&[3, 1000]));
    head.extend([0; 16]);
    head.extend(be16(&[50, 0, 550, 700, u16::from(bold), 8, 2, 1, 0]));
    let mut hhea = be32(&[0x1_0000]);
    hhea.extend(be16(&[
        800, 65_336, 200, 600, 50, 50, 550, 1, 0, 0, 0, 0, 0, 0, 0, glyphs,
    ]));
    let mut maxp = be32(&[0x1_0000]);
    maxp.extend(be16(&[glyphs, 4, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0]));
    let mut post = be32(&[0x3_0000, 0]);
    post.extend(be16(&[65_436, 50]));
    post.extend(be32(&[0; 5]));
    let tables = [
        (b"OS/2", os2(range, bold)),
        (b"cmap", cmap(range)),
        (b"glyf", glyf),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", be16(&[600, 50]).repeat(usize::from(glyphs))),
        (b"loca", be32(&places)),
        (b"maxp", maxp),
        (b"name", names(family, bold)),
        (b"post", post),
    ];
    let mut out = be32(&[0x1_0000]);
    out.extend(be16(&[short(tables.len()), 128, 3, 32]));
    let mut content = Vec::new();
    let begins = 12 + 16 * tables.len();
    for (name, table) in tables {
        out.extend(*name);
        out.extend(be32(&[0, long(begins + content.len()), long(table.len())]));
        content.extend(table);
        content.resize(content.len().next_multiple_of(4), 0);
    }
    out.extend(content);
    out
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Writes the places of a paper as a PDF with the structure that a reader hears.

use std::collections::BTreeMap;
use std::num::NonZeroU16;
use std::ops::Range;

use kit_document::Paper;
use krilla::color::rgb;
use krilla::configure::{Accessibility, Archival, ConfigurationBuilder};
use krilla::destination::XyzDestination;
use krilla::geom::{PathBuilder, Point, Rect};
use krilla::metadata::{DateTime, Metadata, TextDirection};
use krilla::num::NormalizedF32;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule};
use krilla::surface::Surface;
use krilla::tagging::{
    ArtifactType, ContentTag, Identifier, Node, TableHeaderScope, Tag, TagGroup, TagTree,
};
use krilla::text::{Font, GlyphId, KrillaGlyph};
use krilla::{Document, SerializeSettings};
use parley::Layout;

use super::Points;
use super::flow::{Drawn, Flow, Mark, PAGE, Placed, Section};

/// The rows of one group in the structure: PDF/A allows 8,191 children of one element.
const GROUP: usize = 1_000;

struct Writer {
    fonts: BTreeMap<(u64, u32), Font>,
    /// What was drawn for each numbered text.
    items: Vec<Vec<Identifier>>,
    colour: rgb::Color,
}

fn settings() -> Option<SerializeSettings> {
    let configuration = ConfigurationBuilder::new()
        .with_archival_validator(Archival::A2_A)
        .with_accessibility_validator(Accessibility::UA1)
        .finish()
        .ok()?;
    Some(SerializeSettings {
        configuration,
        ..SerializeSettings::default()
    })
}

/// The time of `2026-12-01T09:15:04.120Z`.
fn time(text: &str) -> Option<DateTime> {
    let part = |range: Range<usize>| text.get(range)?.parse::<u8>().ok();
    if !text.ends_with('Z') {
        return None;
    }
    Some(
        DateTime::new(text.get(0..4)?.parse().ok()?)
            .month(part(5..7)?)
            .day(part(8..10)?)
            .hour(part(11..13)?)
            .minute(part(14..16)?)
            .second(part(17..19)?)
            .utc_offset_hour(0)
            .utc_offset_minute(0),
    )
}

fn metadata(paper: &Paper) -> Option<Metadata> {
    let direction = if paper.right_to_left {
        TextDirection::RightToLeft
    } else {
        TextDirection::LeftToRight
    };
    Some(
        Metadata::new()
            .title(paper.title.clone())
            .authors(vec![paper.issuer.clone()])
            .language(paper.language.clone())
            .creation_date(time(&paper.made_at)?)
            .text_direction(direction),
    )
}

pub(crate) fn written(paper: &Paper, flow: &Flow) -> Option<Vec<u8>> {
    let mut document = Document::new_with(settings()?);
    document.set_metadata(metadata(paper)?);
    let [red, green, blue] = paper.colour;
    let mut writer = Writer {
        fonts: BTreeMap::new(),
        items: vec![Vec::new(); flow.items],
        colour: rgb::Color::new(red, green, blue),
    };
    for placed in &flow.pages {
        let mut page = document.start_page_with(PageSettings::from_wh(PAGE.0, PAGE.1)?);
        let mut surface = page.surface();
        for one in placed {
            writer.draw(&mut surface, one)?;
        }
        surface.finish();
        page.finish();
    }
    let mut outline = Outline::new();
    for mark in &flow.bookmarks {
        let place = XyzDestination::new(mark.page, Point { x: 0.0, y: mark.y });
        outline.push_child(OutlineNode::new(mark.text.clone(), place));
    }
    document.set_outline(outline);
    document.set_tag_tree(writer.tree(paper, &flow.sections)?);
    document.finish().ok()
}

fn fill(colour: rgb::Color) -> Fill {
    Fill {
        paint: colour.into(),
        opacity: NormalizedF32::ONE,
        rule: FillRule::default(),
    }
}

impl Writer {
    #[expect(clippy::float_arithmetic, reason = "places on a page, never money")]
    fn draw(&mut self, surface: &mut Surface<'_>, placed: &Placed) -> Option<()> {
        let aside = krilla::tagging::Artifact::with_kind(ArtifactType::Other);
        let tag = match placed.mark {
            Mark::Item(_) => ContentTag::Other,
            Mark::Aside => ContentTag::Artifact(aside),
        };
        let identifier = surface.start_tagged(tag);
        let black = rgb::Color::new(0, 0, 0);
        match &placed.drawn {
            Drawn::Lines {
                text,
                layout,
                lines,
                until,
                coloured,
            } => {
                let colour = if *coloured { self.colour } else { black };
                surface.set_fill(Some(fill(colour)));
                self.lines(surface, (placed.x, placed.y), text, layout, lines, *until)?;
            }
            Drawn::Rule(width) => {
                surface.set_fill(Some(fill(self.colour)));
                let mut path = PathBuilder::new();
                path.push_rect(Rect::from_xywh(placed.x, placed.y, *width, 0.7)?);
                surface.draw_path(&path.finish()?);
            }
            Drawn::Modules(module, strips) => {
                surface.set_fill(Some(fill(black)));
                let mut path = PathBuilder::new();
                for (x, y, length) in strips {
                    let (x, y) = (placed.x + x * module, placed.y + y * module);
                    path.push_rect(Rect::from_xywh(x, y, length * module, *module)?);
                }
                surface.draw_path(&path.finish()?);
            }
        }
        surface.end_tagged();
        if let Mark::Item(number) = placed.mark {
            self.items.get_mut(number)?.push(identifier);
        }
        Some(())
    }

    #[expect(clippy::float_arithmetic, reason = "places on a page, never money")]
    fn lines(
        &mut self,
        surface: &mut Surface<'_>,
        (left, top): (Points, Points),
        text: &str,
        layout: &Layout<()>,
        lines: &Range<usize>,
        until: Option<Points>,
    ) -> Option<()> {
        let mut y = top;
        for index in lines.clone() {
            let line = layout.get(index)?;
            let metrics = line.metrics();
            let base = y + (metrics.baseline - metrics.block_min_coord);
            y += metrics.line_height;
            // Spaces at the end of a line hang over: on the right, or on the left from right to left.
            let hangs = if layout.is_rtl() {
                0.0
            } else {
                metrics.hanging_advance
            };
            let shown = metrics.advance - hangs;
            let mut x = left + until.map_or(0.0, |width| width - shown);
            for run in line.runs() {
                let size = run.font_size();
                let mut glyphs: Vec<KrillaGlyph> = Vec::new();
                let from = x;
                for cluster in run.visual_clusters() {
                    if cluster.is_ligature_continuation() {
                        if let Some(glyph) = glyphs.last_mut() {
                            let more = cluster.text_range();
                            glyph.text_range.start = glyph.text_range.start.min(more.start);
                            glyph.text_range.end = glyph.text_range.end.max(more.end);
                        }
                        continue;
                    }
                    for glyph in cluster.glyphs() {
                        glyphs.push(KrillaGlyph::new(
                            GlyphId::new(glyph.id),
                            glyph.advance / size,
                            glyph.x / size,
                            // Down is positive for the one library and negative for the other.
                            -glyph.y / size,
                            0.0,
                            cluster.text_range(),
                            None,
                        ));
                        x += glyph.advance;
                    }
                }
                if glyphs.is_empty() {
                    continue;
                }
                let font = self.font(run.font())?;
                let start = Point { x: from, y: base };
                surface.draw_glyphs(start, &glyphs, font, text, size, false);
            }
        }
        Some(())
    }

    fn font(&mut self, font: &parley::FontData) -> Option<Font> {
        let key = (font.data.id(), font.index);
        if let Some(known) = self.fonts.get(&key) {
            return Some(known.clone());
        }
        let bytes = font.data.data().to_vec();
        let made = Font::new(bytes.into(), font.index)?;
        self.fonts.insert(key, made.clone());
        Some(made)
    }

    fn leaves(&self, number: usize) -> Option<Vec<Node>> {
        let drawn = self.items.get(number)?;
        Some(drawn.iter().copied().map(Node::Leaf).collect())
    }

    fn cell(&self, number: usize, head: Option<TableHeaderScope>) -> Option<Node> {
        let leaves = self.leaves(number)?;
        let group = match head {
            Some(scope) => TagGroup::with_children(Tag::TH(scope), leaves),
            None => TagGroup::with_children(Tag::TD, leaves),
        };
        Some(Node::Group(group))
    }

    fn table(&self, head: Option<&[usize]>, rows: &[Vec<usize>], named: bool) -> Option<Node> {
        let mut table = TagGroup::new(Tag::Table);
        if let Some(head) = head {
            let mut row = TagGroup::new(Tag::TR);
            for number in head {
                row.push(self.cell(*number, Some(TableHeaderScope::Column))?);
            }
            let mut group = TagGroup::new(Tag::THead);
            group.push(row);
            table.push(group);
        }
        for some in rows.chunks(GROUP) {
            let mut group = TagGroup::new(Tag::TBody);
            for numbers in some {
                let mut row = TagGroup::new(Tag::TR);
                for (at, number) in numbers.iter().enumerate() {
                    let scope = (named && at == 0).then_some(TableHeaderScope::Row);
                    row.push(self.cell(*number, scope)?);
                }
                group.push(row);
            }
            table.push(group);
        }
        Some(Node::Group(table))
    }

    fn tree(&self, paper: &Paper, sections: &[Section]) -> Option<TagTree> {
        let mut tree = TagTree::new().with_lang(Some(paper.language.clone()));
        let level = |at: u16| NonZeroU16::new(at);
        for section in sections {
            let node = match section {
                Section::Title(number) => {
                    let tag = Tag::Hn(level(1)?, Some(paper.title.clone()));
                    Node::Group(TagGroup::with_children(tag, self.leaves(*number)?))
                }
                Section::Heading(number, text) => {
                    let tag = Tag::Hn(level(2)?, Some(text.clone()));
                    Node::Group(TagGroup::with_children(tag, self.leaves(*number)?))
                }
                Section::Text(number) => {
                    Node::Group(TagGroup::with_children(Tag::P, self.leaves(*number)?))
                }
                Section::Pairs(pairs) => {
                    let rows: Vec<Vec<usize>> = pairs.iter().map(|pair| pair.to_vec()).collect();
                    self.table(None, &rows, true)?
                }
                Section::Table(head, rows) => self.table(Some(head), rows, false)?,
                Section::Code(number, meaning) => {
                    let tag = Tag::Figure(Some(meaning.clone()));
                    Node::Group(TagGroup::with_children(tag, self.leaves(*number)?))
                }
            };
            tree.push(node);
        }
        Some(tree)
    }
}

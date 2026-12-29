// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Where everything of a paper stands: pages, lines and columns. Nothing is drawn here.

use std::ops::Range;
use std::rc::Rc;

use kit_document::{Block, Column, Look, Paper};
use parley::{BaseDirection, Layout};
use qrcode::{Color, EcLevel, QrCode};

use super::Points;
use super::fonts::{Face, Fonts};

/// A4 in points.
pub(crate) const PAGE: (Points, Points) = (595.28, 841.89);
const MARGIN: Points = 48.0;
/// Where the lines at the foot begin.
const FOOT: Points = 806.0;
/// The last place of the text above them.
const END: Points = 790.0;
/// Space between two columns and between two rows.
const GAP: Points = 8.0;
/// Quiet modules around a QR code (ISO/IEC 18004).
const QUIET: usize = 4;

/// What stands at a place.
pub(crate) enum Drawn {
    /// Some lines of a text; the place is their upper left corner.
    Lines {
        text: Rc<str>,
        layout: Rc<Layout<()>>,
        lines: Range<usize>,
        /// Each line ends at this width instead of beginning at zero.
        until: Option<Points>,
        coloured: bool,
    },
    /// A thin line of this width.
    Rule(Points),
    /// A QR code: the side of one module, and the dark strips as column, row and length.
    Modules(Points, Vec<(Points, Points, Points)>),
}

/// What a drawn thing means to a reader who hears the paper.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mark {
    /// The part with this number.
    Item(usize),
    /// Not read aloud: a line, a page number, a heading that is repeated.
    Aside,
}

/// A drawn thing with its place.
pub(crate) struct Placed {
    pub(crate) x: Points,
    pub(crate) y: Points,
    pub(crate) drawn: Drawn,
    pub(crate) mark: Mark,
}

/// The parts in reading order, each with the numbers of its texts.
pub(crate) enum Section {
    Title(usize),
    Heading(usize, String),
    Text(usize),
    Pairs(Vec<[usize; 2]>),
    Table(Vec<usize>, Vec<Vec<usize>>),
    Code(usize, String),
}

/// A heading for the list beside the pages.
pub(crate) struct Bookmark {
    pub(crate) text: String,
    pub(crate) page: usize,
    pub(crate) y: Points,
}

/// A paper with its places.
pub(crate) struct Flow {
    pub(crate) pages: Vec<Vec<Placed>>,
    pub(crate) sections: Vec<Section>,
    pub(crate) bookmarks: Vec<Bookmark>,
    /// How many texts have a number.
    pub(crate) items: usize,
    fonts: Fonts,
    right_to_left: bool,
    y: Points,
}

/// A box across the page: its left side and width.
#[derive(Clone, Copy)]
struct Span {
    x: Points,
    width: Points,
}

const FULL: Span = Span {
    x: MARGIN,
    width: PAGE.0 - 2.0 * MARGIN,
};

/// A text that is set and waits for its place.
struct Set {
    text: Rc<str>,
    layout: Rc<Layout<()>>,
    until: Option<Points>,
    coloured: bool,
}

/// Marks that turn the direction of a text around could show another name than the true one.
fn plain(text: &str) -> String {
    let turns = |c: char| matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{FEFF}');
    text.chars().filter(|c| !turns(*c)).collect()
}

/// The places of the columns by their shares of the width.
#[expect(clippy::float_arithmetic, reason = "places on a page, never money")]
fn columns(of: &[Column], right_to_left: bool) -> Vec<Span> {
    let all: Points = of.iter().map(|c| Points::from(c.share)).sum();
    let mut x = FULL.x;
    let last = of.len().saturating_sub(1);
    let spans = of.iter().enumerate().map(|(at, column)| {
        let whole = FULL.width * Points::from(column.share) / all;
        let gap = if at == last { 0.0 } else { GAP };
        let span = Span {
            x,
            width: (whole - gap).max(1.0),
        };
        x += whole;
        span
    });
    let mirrored = |span: Span| Span {
        x: PAGE.0 - span.x - span.width,
        ..span
    };
    spans
        .map(|span| if right_to_left { mirrored(span) } else { span })
        .collect()
}

impl Flow {
    /// Places everything; nothing if a letter has no font or a row fits on no page.
    pub(crate) fn of(paper: &Paper, fonts: Fonts) -> Option<Self> {
        let mut flow = Self {
            pages: vec![Vec::new()],
            sections: Vec::new(),
            bookmarks: Vec::new(),
            items: 0,
            fonts,
            right_to_left: paper.right_to_left,
            y: MARGIN,
        };
        flow.head(paper)?;
        for block in &paper.blocks {
            flow.block(block, paper.look)?;
        }
        flow.foot(&paper.issuer)?;
        Some(flow)
    }

    fn face(&self, size: Points, bold: bool) -> Face {
        let direction = if self.right_to_left {
            BaseDirection::Rtl
        } else {
            BaseDirection::Ltr
        };
        Face {
            size,
            bold,
            direction,
        }
    }

    /// Sets a text in a box. Numbers run from left to right in every language and stand at the
    /// end of their box.
    fn set(&mut self, text: &str, mut face: Face, width: Points, number: bool) -> Option<Set> {
        if number {
            face.direction = BaseDirection::Ltr;
        }
        let text: Rc<str> = plain(text).into();
        let layout = Rc::new(self.fonts.set(&text, face, width)?);
        Some(Set {
            text,
            layout,
            until: (number != self.right_to_left).then_some(width),
            coloured: false,
        })
    }

    fn put(&mut self, x: Points, y: Points, drawn: Drawn, mark: Mark) {
        if let Some(page) = self.pages.last_mut() {
            page.push(Placed { x, y, drawn, mark });
        }
    }

    fn put_all(&mut self, set: Set, x: Points, y: Points, mark: Mark) {
        let lines = 0..set.layout.len();
        let drawn = Drawn::Lines {
            text: set.text,
            layout: set.layout,
            lines,
            until: set.until,
            coloured: set.coloured,
        };
        self.put(x, y, drawn, mark);
    }

    fn new_page(&mut self) {
        self.pages.push(Vec::new());
        self.y = MARGIN;
    }

    /// Goes to a new page unless this height still fits.
    #[expect(clippy::float_arithmetic, reason = "places on a page, never money")]
    fn room(&mut self, height: Points) {
        if self.y + height > END && self.y > MARGIN {
            self.new_page();
        }
    }

    fn number(&mut self) -> usize {
        let number = self.items;
        self.items = self.items.saturating_add(1);
        number
    }

    fn mark(&mut self, text: &str) {
        self.bookmarks.push(Bookmark {
            text: text.to_owned(),
            page: self.pages.len().saturating_sub(1),
            y: self.y,
        });
    }

    #[expect(clippy::float_arithmetic, reason = "places on a page, never money")]
    fn head(&mut self, paper: &Paper) -> Option<()> {
        let poster = paper.look == Look::Poster;
        let small = self.face(if poster { 16.0 } else { 10.0 }, false);
        let issuer = self.set(&paper.issuer, small, FULL.width, false)?;
        let height = issuer.layout.height();
        let number = self.number();
        self.put_all(issuer, FULL.x, self.y, Mark::Item(number));
        self.y += height + 4.0;
        let large = self.face(if poster { 34.0 } else { 18.0 }, true);
        let mut title = self.set(&paper.title, large, FULL.width, false)?;
        title.coloured = true;
        let height = title.layout.height();
        let heading = self.number();
        self.mark(&paper.title);
        self.put_all(title, FULL.x, self.y, Mark::Item(heading));
        self.y += height + 12.0;
        self.sections.push(Section::Title(heading));
        self.sections.push(Section::Text(number));
        Some(())
    }

    #[expect(clippy::float_arithmetic, reason = "places on a page, never money")]
    fn block(&mut self, block: &Block, look: Look) -> Option<()> {
        let size = if look == Look::Poster { 18.0 } else { 10.0 };
        match block {
            Block::Heading(text) => self.heading(text, size + 3.0),
            Block::Text(text) => self.text(text, size),
            Block::Pairs(pairs) => self.pairs(pairs, size),
            Block::Table { columns, rows } => self.table(columns, rows, size - 1.0),
            Block::Code {
                address,
                short,
                meaning,
            } => {
                let square = if look == Look::Poster { 320.0 } else { 110.0 };
                self.code(address, short, meaning, square)
            }
        }
    }

    #[expect(clippy::float_arithmetic, reason = "places on a page, never money")]
    fn heading(&mut self, text: &str, size: Points) -> Option<()> {
        let face = self.face(size, true);
        let mut set = self.set(text, face, FULL.width, false)?;
        set.coloured = true;
        let height = set.layout.height();
        self.y += 6.0;
        // A heading never stands alone at the end of a page.
        self.room(height + 48.0);
        let number = self.number();
        self.mark(text);
        self.put_all(set, FULL.x, self.y, Mark::Item(number));
        self.y += height + 6.0;
        self.sections
            .push(Section::Heading(number, text.to_owned()));
        Some(())
    }

    /// A paragraph; it goes on to the next page line by line.
    #[expect(clippy::float_arithmetic, reason = "places on a page, never money")]
    fn text(&mut self, text: &str, size: Points) -> Option<()> {
        let face = self.face(size, false);
        let set = self.set(text, face, FULL.width, false)?;
        let number = self.number();
        let heights: Vec<Points> = set
            .layout
            .lines()
            .map(|l| l.metrics().line_height)
            .collect();
        let mut from = 0_usize;
        while from < heights.len() {
            let mut until = from;
            let mut height = 0.0;
            for next in heights.get(from..)? {
                if self.y + height + next > END {
                    break;
                }
                height += next;
                until = until.saturating_add(1);
            }
            if until == from {
                if self.y <= MARGIN {
                    return None;
                }
                self.new_page();
                continue;
            }
            let drawn = Drawn::Lines {
                text: Rc::clone(&set.text),
                layout: Rc::clone(&set.layout),
                lines: from..until,
                until: set.until,
                coloured: false,
            };
            self.put(FULL.x, self.y, drawn, Mark::Item(number));
            self.y += height;
            from = until;
        }
        self.y += GAP;
        self.sections.push(Section::Text(number));
        Some(())
    }

    /// Sets the cells of a row, finds room for the highest and puts all of them.
    fn row(&mut self, cells: Vec<(Set, Span)>) -> Vec<usize> {
        let numbers = cells.iter().map(|_| self.number()).collect::<Vec<_>>();
        for ((set, span), number) in cells.into_iter().zip(&numbers) {
            self.put_all(set, span.x, self.y, Mark::Item(*number));
        }
        numbers
    }

    #[expect(clippy::float_arithmetic, reason = "places on a page, never money")]
    fn pairs(&mut self, pairs: &[[String; 2]], size: Points) -> Option<()> {
        let column = |share, number| Column {
            title: String::new(),
            number,
            share,
        };
        let spans = columns(&[column(2, false), column(3, false)], self.right_to_left);
        let (name_at, value_at) = (*spans.first()?, *spans.last()?);
        let mut all = Vec::with_capacity(pairs.len());
        for [name, value] in pairs {
            let (light, strong) = (self.face(size, false), self.face(size, true));
            let name = self.set(name, light, name_at.width, false)?;
            let value = self.set(value, strong, value_at.width, false)?;
            let height = name.layout.height().max(value.layout.height());
            self.room_for_row(height)?;
            let numbers = self.row(vec![(name, name_at), (value, value_at)]);
            all.push([*numbers.first()?, *numbers.last()?]);
            self.y += height + 4.0;
        }
        self.y += GAP;
        self.sections.push(Section::Pairs(all));
        Some(())
    }

    #[expect(clippy::float_arithmetic, reason = "places on a page, never money")]
    fn room_for_row(&mut self, height: Points) -> Option<()> {
        self.room(height);
        (self.y + height <= END).then_some(())
    }

    /// The headings of a table with the line below them.
    fn headings(&mut self, of: &[Column], spans: &[Span], size: Points) -> Option<Vec<Set>> {
        let face = self.face(size, true);
        of.iter()
            .zip(spans)
            .map(|(column, span)| self.set(&column.title, face, span.width, column.number))
            .collect()
    }

    #[expect(clippy::float_arithmetic, reason = "places on a page, never money")]
    fn table(&mut self, of: &[Column], rows: &[Vec<String>], size: Points) -> Option<()> {
        let spans = columns(of, self.right_to_left);
        let head = self.headings(of, &spans, size)?;
        let head_height = head
            .iter()
            .map(|s| s.layout.height())
            .fold(0.0, Points::max)
            + 6.0;
        self.room(head_height + 40.0);
        let titles = self.row(head.into_iter().zip(spans.iter().copied()).collect());
        self.below_head(head_height);
        let mut all = Vec::with_capacity(rows.len());
        for row in rows {
            let face = self.face(size, false);
            let mut cells = Vec::with_capacity(row.len());
            for ((text, column), span) in row.iter().zip(of).zip(&spans) {
                cells.push((self.set(text, face, span.width, column.number)?, *span));
            }
            let heights = cells.iter().map(|(set, _)| set.layout.height());
            let height = heights.fold(0.0, Points::max);
            if self.y + height > END {
                self.new_page();
                let head = self.headings(of, &spans, size)?;
                for (set, span) in head.into_iter().zip(&spans) {
                    self.put_all(set, span.x, self.y, Mark::Aside);
                }
                self.below_head(head_height);
                if self.y + height > END {
                    return None;
                }
            }
            all.push(self.row(cells));
            self.y += height + 3.0;
        }
        self.y += GAP;
        self.sections.push(Section::Table(titles, all));
        Some(())
    }

    #[expect(clippy::float_arithmetic, reason = "places on a page, never money")]
    fn below_head(&mut self, height: Points) {
        self.y += height;
        self.put(FULL.x, self.y - 3.0, Drawn::Rule(FULL.width), Mark::Aside);
        self.y += 2.0;
    }

    #[expect(clippy::float_arithmetic, reason = "places on a page, never money")]
    fn code(&mut self, address: &str, short: &str, meaning: &str, side: Points) -> Option<()> {
        let code = QrCode::with_error_correction_level(address, EcLevel::M).ok()?;
        let width = code.width();
        let modules = Points::from(u16::try_from(width.checked_add(QUIET.checked_mul(2)?)?).ok()?);
        let module = side / modules;
        self.room_for_row(side + 24.0)?;
        let strips = strips(&code.to_colors(), width)?;
        let number = self.number();
        let left = if side > 200.0 {
            (PAGE.0 - side) / 2.0
        } else if self.right_to_left {
            PAGE.0 - MARGIN - side
        } else {
            MARGIN
        };
        self.put(
            left,
            self.y,
            Drawn::Modules(module, strips),
            Mark::Item(number),
        );
        self.y += side;
        self.sections
            .push(Section::Code(number, meaning.to_owned()));
        if !short.is_empty() {
            let letters = if side > 200.0 { 22.0 } else { 10.0 };
            let face = self.face(letters, true);
            let set = self.set(short, face, side, true)?;
            let height = set.layout.height();
            let number = self.number();
            self.put_all(set, left, self.y, Mark::Item(number));
            self.y += height;
            self.sections.push(Section::Text(number));
        }
        self.y += GAP;
        Some(())
    }

    /// The issuer and the page number at the foot of every page.
    #[expect(clippy::float_arithmetic, reason = "places on a page, never money")]
    fn foot(&mut self, issuer: &str) -> Option<()> {
        let of = self.pages.len();
        for index in 0..of {
            let half = FULL.width / 2.0;
            let face = self.face(8.0, false);
            let name = self.set(issuer, face, half, false)?;
            let page = format!("{} / {of}", index.checked_add(1)?);
            let mut page = self.set(&page, face, half, true)?;
            page.until = (!self.right_to_left).then_some(half);
            let (start, end) = (FULL.x, FULL.x + half);
            let (name_x, page_x) = if self.right_to_left {
                (end, start)
            } else {
                (start, end)
            };
            for (set, x) in [(name, name_x), (page, page_x)] {
                let drawn = Drawn::Lines {
                    lines: 0..set.layout.len().min(1),
                    text: set.text,
                    layout: set.layout,
                    until: set.until,
                    coloured: false,
                };
                self.pages.get_mut(index)?.push(Placed {
                    x,
                    y: FOOT,
                    drawn,
                    mark: Mark::Aside,
                });
            }
        }
        Some(())
    }
}

/// The dark modules of every row as strips, with the quiet zone around them.
#[expect(clippy::float_arithmetic, reason = "places on a page, never money")]
fn strips(colours: &[Color], width: usize) -> Option<Vec<(Points, Points, Points)>> {
    let place = |at: usize| Some(Points::from(u16::try_from(at.checked_add(QUIET)?).ok()?));
    let mut strips = Vec::new();
    for (y, row) in colours.chunks(width.max(1)).enumerate() {
        let mut from = None;
        let ends = row.iter().copied().chain([Color::Light]).enumerate();
        for (x, colour) in ends {
            match (colour, from) {
                (Color::Dark, None) => from = Some(x),
                (Color::Light, Some(start)) => {
                    strips.push((place(start)?, place(y)?, place(x)? - place(start)?));
                    from = None;
                }
                _ => {}
            }
        }
    }
    Some(strips)
}

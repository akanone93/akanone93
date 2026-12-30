// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Forms: which value of a module stands where on a paper. The words come from the text pack of
//! the installation and the values from the module; nothing is guessed. A value that the form
//! does not know, a missing value and a missing word are each a refusal, so that no paper says
//! less than the module meant.

use core::num::NonZeroU64;

use kit_money::{Currency, Instant, Money};
use serde_json::{Map, Value};

use crate::{Block, Column, Look, Paper};

/// The words of one language, as the text pack of the installation gives them.
pub trait Words: Send + Sync {
    /// The text of a key; nothing where the pack has none that was checked by a person.
    fn word(&self, key: &str) -> Option<String>;
}

impl<F: Fn(&str) -> Option<String> + Send + Sync> Words for F {
    fn word(&self, key: &str) -> Option<String> {
        self(key)
    }
}

/// The parts of a percent in a millionth share, and of a whole in thousandths.
const MYRIAD: NonZeroU64 = NonZeroU64::new(10_000).unwrap();
const THOUSAND: NonZeroU64 = NonZeroU64::new(1_000).unwrap();

/// How a value is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// As it is.
    Text,
    /// Several texts, one after the other.
    List,
    /// A whole number.
    Count,
    /// Millionths, shown in percent.
    Percent,
    /// A quantity in thousandths.
    Thousandths,
    /// An amount as decimal text, in the currency beside it.
    Amount,
    /// An amount in minor units, in the currency beside it.
    Minor,
    /// An amount with its currency, as the interface writes it.
    Money,
    /// A day, such as `2026-12-01`.
    Day,
    /// A moment: milliseconds since 1970, or as text in UTC.
    Moment,
    /// A name of the system with a word for it in the text pack.
    Word,
}

/// One value on a paper.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    name: &'static str,
    at: &'static str,
    shape: Shape,
    share: u8,
    needed: bool,
}

impl Field {
    /// A value that must be there. Its name is its place and the key of its heading.
    #[must_use]
    pub const fn new(name: &'static str, shape: Shape) -> Self {
        Self {
            name,
            at: name,
            shape,
            share: 2,
            needed: true,
        }
    }

    /// Where it stands, if not under its name: names with dots between them.
    #[must_use]
    pub const fn at(self, at: &'static str) -> Self {
        Self { at, ..self }
    }

    /// Its part of the width of a table.
    #[must_use]
    pub const fn share(self, share: u8) -> Self {
        Self { share, ..self }
    }

    /// It may be missing; its line is then left out.
    #[must_use]
    pub const fn maybe(self) -> Self {
        Self {
            needed: false,
            ..self
        }
    }
}

/// A part of a form.
#[derive(Clone, Copy, Debug)]
pub enum Part {
    /// Names with their values.
    Fields(&'static [Field]),
    /// A table: where its rows are, and their values.
    Table(&'static str, &'static [Field]),
    /// A heading of the text pack.
    Heading(&'static str),
    /// A paragraph of the text pack.
    Text(&'static str),
    /// The QR code of the paper.
    Code,
}

/// What a kind of paper looks like.
#[derive(Clone, Copy, Debug)]
pub struct Form {
    /// Its name in the keys of the text pack.
    pub name: &'static str,
    /// How it looks.
    pub look: Look,
    /// Its parts from top to bottom.
    pub parts: &'static [Part],
    /// What the content holds beside them and nobody needs on the paper.
    pub unprinted: &'static [&'static str],
}

/// Who gives the paper out, and in which language.
pub struct House<'a> {
    /// The public name of the institution.
    pub issuer: &'a str,
    /// The colour of its headings.
    pub colour: [u8; 3],
    /// The seconds that its time is ahead of UTC.
    pub offset_seconds: i32,
    /// Tag of the language.
    pub language: &'a str,
    /// The language is read from right to left.
    pub right_to_left: bool,
    /// Its words.
    pub words: &'a dyn Words,
}

/// The QR code of a paper and the short code below it.
#[derive(Clone, Copy)]
pub struct Mark<'a> {
    /// What it holds.
    pub address: &'a str,
    /// What people type.
    pub short: &'a str,
}

/// Why a form cannot be filled. It names places and keys, never a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormFault {
    /// The content has something that the form does not know.
    Unknown(String),
    /// A value is missing or has another shape.
    Value(String),
    /// The text pack has no word for this key.
    Word(String),
    /// The paper as a whole is not one that can be drawn.
    Paper,
}

/// Where the values of a paper or of a row are read.
struct Reader<'a> {
    form: &'a Form,
    house: &'a House<'a>,
    currency: Option<&'a str>,
}

fn find<'v>(value: &'v Value, at: &str) -> Option<&'v Value> {
    let found = at
        .split('.')
        .try_fold(value, |value, name| value.get(name))?;
    (!found.is_null()).then_some(found)
}

/// Refuses what no field, table or note of the form names.
fn known(value: &Map<String, Value>, before: &str, names: &[&str]) -> Result<(), FormFault> {
    for (name, value) in value {
        let place = format!("{before}{name}");
        match value {
            _ if names.contains(&&*place) => {}
            Value::Null => {}
            Value::Object(inner) if !inner.is_empty() => known(inner, &format!("{place}."), names)?,
            _ => return Err(FormFault::Unknown(place)),
        }
    }
    Ok(())
}

impl Reader<'_> {
    fn word(&self, key: &str) -> Result<String, FormFault> {
        let found = self.house.words.word(key);
        let found = found.filter(|word| !word.trim().is_empty());
        found.ok_or_else(|| FormFault::Word(key.to_owned()))
    }

    fn label(&self, name: &str) -> Result<String, FormFault> {
        self.word(&format!("paper.{}.{name}", self.form.name))
    }

    fn number(&self, text: &str) -> Result<String, FormFault> {
        Ok(text.replace('.', &self.word("paper.format.decimal")?))
    }

    fn day(&self, day: &str) -> Result<Option<String>, FormFault> {
        let mut parts = day.split('-');
        let (Some(year), Some(month), Some(date), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Ok(None);
        };
        let digits = |text: &str, length| {
            text.len() == length && text.bytes().all(|digit| digit.is_ascii_digit())
        };
        if !(digits(year, 4) && digits(month, 2) && digits(date, 2)) {
            return Ok(None);
        }
        let form = self.word("paper.format.day")?;
        let day = form.replace("{year}", year).replace("{month}", month);
        Ok(Some(day.replace("{day}", date)))
    }

    /// The time at the institution, not that of the machine.
    fn moment(&self, value: &Value) -> Result<Option<String>, FormFault> {
        let at = match value {
            Value::String(text) => Instant::parse(text).ok(),
            value => value
                .as_i64()
                .and_then(|ms| Instant::from_unix_millis(ms).ok()),
        };
        let ahead = i64::from(self.house.offset_seconds).saturating_mul(1_000);
        let local = at.and_then(|at| at.unix_millis().checked_add(ahead));
        let Some(local) = local.and_then(|ms| Instant::from_unix_millis(ms).ok()) else {
            return Ok(None);
        };
        let text = local.to_string();
        let (Some(day), Some(time)) = (text.get(..10), text.get(11..16)) else {
            return Ok(None);
        };
        Ok(self.day(day)?.map(|day| format!("{day} {time}")))
    }

    fn amount(&self, code: Option<&str>, units: &Value) -> Option<(Currency, String)> {
        let currency = Currency::parse(code.or(self.currency)?).ok()?;
        let money = match units {
            Value::String(text) if code.is_none() => Money::from_decimal_text(currency, text).ok(),
            Value::String(text) => Some(Money::new(currency, text.parse().ok()?)),
            units => Some(Money::new(currency, units.as_i64()?)),
        }?;
        Some((currency, money.to_decimal_text()))
    }

    /// A value as it is printed; nothing if it has another shape. `alone`: outside a table,
    /// where an amount names its currency.
    fn shown(
        &self,
        field: &Field,
        value: &Value,
        alone: bool,
    ) -> Result<Option<String>, FormFault> {
        let text = || value.as_str().filter(|text| !text.trim().is_empty());
        Ok(match field.shape {
            Shape::Text => text().map(str::to_owned),
            Shape::List => value.as_array().and_then(|all| {
                let all: Option<Vec<&str>> = all.iter().map(Value::as_str).collect();
                all.map(|all| all.join(" · "))
            }),
            Shape::Count => whole(value).map(|count| count.to_string()),
            Shape::Percent | Shape::Thousandths => match whole(value) {
                Some(parts) if field.shape == Shape::Percent => {
                    Some(self.number(&format!("{} %", decimals(parts, MYRIAD, 2)))?)
                }
                Some(parts) => Some(self.number(&decimals(parts, THOUSAND, 0))?),
                None => None,
            },
            Shape::Day => match text() {
                Some(day) => self.day(day)?,
                None => None,
            },
            Shape::Moment => self.moment(value)?,
            Shape::Word => match text().filter(|name| is_name(name)) {
                Some(name) => {
                    let name = name.to_ascii_lowercase();
                    Some(self.label(&format!("{}.{name}", field.name))?)
                }
                None => None,
            },
            Shape::Amount | Shape::Minor | Shape::Money => {
                let as_text = matches!(field.shape, Shape::Amount);
                let read = if matches!(field.shape, Shape::Money) {
                    let code = code_of(value).and_then(Value::as_str);
                    let units = value.get("minorUnits").or_else(|| value.get("minor_units"));
                    code.zip(units)
                        .and_then(|(code, units)| self.amount(Some(code), units))
                } else if value.is_string() == as_text {
                    self.amount(None, value)
                } else {
                    None
                };
                match read {
                    Some((currency, number)) => {
                        let number = self.number(&number)?;
                        let named = alone || self.currency != Some(currency.code());
                        Some(if named {
                            format!("{} {number}", currency.code())
                        } else {
                            number
                        })
                    }
                    None => None,
                }
            }
        })
    }

    fn value(&self, field: &Field, from: &Value, alone: bool) -> Result<Option<String>, FormFault> {
        let missing = || FormFault::Value(field.at.to_owned());
        let blank = |value: &&Value| value.as_str().is_some_and(|text| text.trim().is_empty());
        let found = find(from, field.at).filter(|value| field.needed || !blank(value));
        let Some(value) = found else {
            return if field.needed {
                Err(missing())
            } else {
                Ok(None)
            };
        };
        self.shown(field, value, alone)?
            .map(Some)
            .ok_or_else(missing)
    }

    fn table(&self, content: &Value, at: &str, fields: &[Field]) -> Result<Block, FormFault> {
        let wrong = || FormFault::Value(at.to_owned());
        let rows = find(content, at)
            .and_then(Value::as_array)
            .ok_or_else(wrong)?;
        let mut names: Vec<&str> = fields.iter().map(|field| field.at).collect();
        names.push("currency");
        let skipped = format!("{at}.");
        names.extend(
            self.form
                .unprinted
                .iter()
                .filter_map(|name| name.strip_prefix(&*skipped)),
        );
        let columns = fields.iter().map(|field| {
            Ok(Column {
                title: self.label(field.name)?,
                number: matches!(
                    field.shape,
                    Shape::Amount
                        | Shape::Minor
                        | Shape::Money
                        | Shape::Count
                        | Shape::Percent
                        | Shape::Thousandths
                ),
                share: field.share,
            })
        });
        let columns = columns.collect::<Result<_, FormFault>>()?;
        let rows = rows.iter().map(|row| {
            known(row.as_object().ok_or_else(wrong)?, "", &names)?;
            let cells = fields.iter().map(|field| {
                let cell = self.value(field, row, false)?;
                Ok(cell.unwrap_or_default())
            });
            cells.collect::<Result<Vec<_>, FormFault>>()
        });
        let rows = rows.collect::<Result<_, _>>()?;
        Ok(Block::Table { columns, rows })
    }
}

fn is_name(name: &str) -> bool {
    name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// A whole number, as the interface writes a small one, a large one and a share.
fn whole(value: &Value) -> Option<i64> {
    let value = value.get("value").unwrap_or(value);
    value.as_i64().or_else(|| value.as_str()?.parse().ok())
}

/// The currency of an amount or of a part of the content.
fn code_of(value: &Value) -> Option<&Value> {
    value.get("currency").or_else(|| value.get("currencyCode"))
}

/// A number of parts of a unit with the decimals that it needs, and at least `least`.
fn decimals(parts: i64, unit: NonZeroU64, least: usize) -> String {
    let sign = if parts < 0 { "-" } else { "" };
    let parts = parts.unsigned_abs();
    let width = unit.to_string().len().saturating_sub(1);
    let mut after = format!("{:0width$}", parts % unit);
    while after.len() > least && after.ends_with('0') {
        after.pop();
    }
    let point = if after.is_empty() { "" } else { "." };
    format!("{sign}{}{point}{after}", parts / unit)
}

impl Form {
    /// The keys that the text pack needs for every paper of this form. Those of
    /// [`Shape::Word`] come with the values.
    #[must_use]
    pub fn keys(&self) -> Vec<String> {
        let mut names = vec!["title"];
        for part in self.parts {
            match part {
                Part::Fields(fields) | Part::Table(_, fields) => {
                    names.extend(fields.iter().map(|field| field.name));
                }
                Part::Heading(name) | Part::Text(name) => names.push(name),
                Part::Code => names.push("code"),
            }
        }
        let own = names
            .iter()
            .map(|name| format!("paper.{}.{name}", self.name));
        let shared = ["paper.format.day", "paper.format.decimal"].map(str::to_owned);
        own.chain(shared).collect()
    }

    /// Fills the form with everything that the content says.
    ///
    /// # Errors
    /// [`FormFault`]; nothing is left out in silence.
    pub fn fill(
        &self,
        content: &Value,
        house: &House<'_>,
        made_at: Instant,
        mark: Option<Mark<'_>>,
    ) -> Result<Paper, FormFault> {
        let mut names = vec!["currency"];
        names.extend(self.unprinted);
        for part in self.parts {
            match part {
                Part::Fields(fields) => names.extend(fields.iter().map(|field| field.at)),
                Part::Table(at, _) => names.push(at),
                Part::Heading(_) | Part::Text(_) | Part::Code => {}
            }
        }
        let outer = content.as_object().ok_or(FormFault::Paper)?;
        known(outer, "", &names)?;
        // The currency of a paper is the one beside its first amount.
        let currency = outer.values().find_map(code_of);
        let currency = outer.get("currency").or(currency).and_then(Value::as_str);
        let reader = Reader {
            form: self,
            house,
            currency,
        };
        let mut blocks = Vec::new();
        let mut has_code = false;
        for part in self.parts {
            match part {
                Part::Fields(fields) => {
                    let mut pairs = Vec::new();
                    for field in *fields {
                        if let Some(value) = reader.value(field, content, true)? {
                            pairs.push([reader.label(field.name)?, value]);
                        }
                    }
                    if !pairs.is_empty() {
                        blocks.push(Block::Pairs(pairs));
                    }
                }
                Part::Table(at, fields) => blocks.push(reader.table(content, at, fields)?),
                Part::Heading(name) => blocks.push(Block::Heading(reader.label(name)?)),
                Part::Text(name) => blocks.push(Block::Text(reader.label(name)?)),
                Part::Code => {
                    let mark = mark.ok_or_else(|| FormFault::Value("code".to_owned()))?;
                    has_code = true;
                    blocks.push(Block::Code {
                        address: mark.address.to_owned(),
                        short: mark.short.to_owned(),
                        meaning: reader.label("code")?,
                    });
                }
            }
        }
        let paper = Paper {
            language: house.language.to_owned(),
            right_to_left: house.right_to_left,
            title: reader.label("title")?,
            issuer: house.issuer.to_owned(),
            made_at: made_at.to_string(),
            look: self.look,
            colour: house.colour,
            blocks,
        };
        // A code that the form has no place for would be lost.
        let whole = paper.sound() && has_code == mark.is_some();
        whole.then_some(paper).ok_or(FormFault::Paper)
    }
}

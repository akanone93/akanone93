// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The registration of one external system (`GRD-073`, `GRD-076`): data, read strictly. A member
//! that is not known, a place named twice and a path used twice make all of it void.

use proofs::{Hash, Text, Word as _};

use crate::json::{self, Json};
use crate::reading::{Field, Format};

const LARGEST: usize = 65_536;
const METHODS: [&str; 5] = ["GET", "POST", "PUT", "PATCH", "DELETE"];
/// Headers that change where a request goes, what it is, or who sends it.
const FORBIDDEN: [&str; 13] = [
    "host",
    "authorization",
    "cookie",
    "connection",
    "content-length",
    "content-encoding",
    "transfer-encoding",
    "upgrade",
    "te",
    "trailer",
    "forwarded",
    "expect",
    "location",
];

/// The hash of a registration, which its two signers sign.
#[must_use]
pub fn digest(registration: &[u8]) -> Option<Hash> {
    Registration::read(registration).map(|_| Hash::of(registration))
}

pub(crate) struct Registration {
    pub(crate) system: Text,
    pub(crate) version: i64,
    pub(crate) address: String,
    pub(crate) credential_header: String,
    pub(crate) operations: Vec<Operation>,
}

pub(crate) struct Operation {
    pub(crate) name: Text,
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) format: Format,
    /// The form of the reply, in which the status stands.
    pub(crate) answer: Option<Format>,
    pub(crate) headers: Vec<String>,
    pub(crate) max_bytes: usize,
    pub(crate) most_count: i64,
    pub(crate) most_amount: i64,
    pub(crate) hash_only: bool,
    /// Every place at which anything may stand.
    pub(crate) places: Vec<String>,
    pub(crate) kind: Kind,
}

pub(crate) enum Kind {
    /// With money: every payment needs a permit.
    Value(Value),
    /// Without money.
    Enquiry,
    /// A text; under the sender name for cash it needs a permit (`GRD-077`).
    Text(Cash),
}

pub(crate) struct Value {
    pub(crate) amount: String,
    /// Whether the amount has the decimals of its currency; otherwise it is in smallest units.
    pub(crate) decimals: bool,
    pub(crate) number: bool,
    pub(crate) currency: String,
    pub(crate) reference: String,
    pub(crate) destination: Vec<Piece>,
    pub(crate) status: String,
}

/// A part of the machine form of a destination.
pub(crate) enum Piece {
    Literal(String),
    At(String),
}

pub(crate) struct Cash {
    pub(crate) sender: String,
    pub(crate) text: String,
    pub(crate) name: String,
    pub(crate) others: Vec<String>,
    pub(crate) template: String,
    pub(crate) status: String,
}

/// The members of one object; what is not taken makes it void.
struct Members(Vec<(String, Json)>);

impl Members {
    fn of(value: Json) -> Option<Self> {
        match value {
            Json::Object(members) => Some(Self(members)),
            _ => None,
        }
    }

    fn maybe(&mut self, name: &str) -> Option<Json> {
        let at = self.0.iter().position(|one| one.0 == name)?;
        Some(self.0.remove(at).1)
    }

    fn text(&mut self, name: &str) -> Option<String> {
        string(self.maybe(name)?)
    }

    fn number(&mut self, name: &str) -> Option<u32> {
        match self.maybe(name)? {
            Json::Number(number) => number.parse().ok(),
            _ => None,
        }
    }

    fn list(&mut self, name: &str) -> Option<Vec<Json>> {
        match self.maybe(name)? {
            Json::Array(items) => Some(items),
            _ => None,
        }
    }

    fn texts(&mut self, name: &str) -> Option<Vec<String>> {
        self.list(name)?.into_iter().map(string).collect()
    }

    fn done<T>(&self, value: T) -> Option<T> {
        self.0.is_empty().then_some(value)
    }
}

fn string(value: Json) -> Option<String> {
    match value {
        Json::Text {
            value,
            escaped: false,
        } if !value.is_empty() => Some(value),
        _ => None,
    }
}

fn token(text: &str, more: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || more.as_bytes().contains(&b))
}

fn unique<'a>(names: impl Iterator<Item = &'a str>) -> bool {
    let mut seen: Vec<String> = names.map(str::to_ascii_lowercase).collect();
    let all = seen.len();
    seen.sort_unstable();
    seen.dedup();
    seen.len() == all
}

impl Registration {
    pub(crate) fn read(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > LARGEST {
            return None;
        }
        let mut all = Members::of(json::read(bytes)?)?;
        let system = Text::read(&all.text("system")?).ok()?;
        let version = i64::from(all.number("version")?);
        let address = all.text("address")?;
        let credential_header = all.text("credential_header")?;
        let operations = all.list("operations")?.into_iter().map(operation);
        let operations: Vec<Operation> = operations.collect::<Option<_>>()?;
        // One host over an encrypted connection: no user, path or query that leads elsewhere.
        let host = address.strip_prefix("https://")?;
        let own = token(&credential_header, "-") && header_name(&credential_header, true);
        let names = unique(operations.iter().map(|one| one.name.as_str()));
        let spoken: Vec<String> = operations
            .iter()
            .map(|one| format!("{} {}", one.method, one.path))
            .collect();
        let apart = operations
            .iter()
            .all(|one| !one.headers.contains(&credential_header));
        let fits = version > 0
            && token(host, ".-:")
            && own
            && names
            && apart
            && unique(spoken.iter().map(String::as_str));
        all.done(Self {
            system,
            version,
            address,
            credential_header,
            operations,
        })
        .filter(|_| fits)
    }
}

/// A name in lower case that changes neither address nor form; the credential may have the one
/// that is made for it.
fn header_name(name: &str, credential: bool) -> bool {
    let forbidden = FORBIDDEN.contains(&name) && !(credential && name == "authorization");
    token(name, "-")
        && !name.bytes().any(|b| b.is_ascii_uppercase())
        && !forbidden
        && !name.starts_with("x-forwarded")
        && !name.starts_with("x-http-method")
        && !name.starts_with("x-original")
        && !name.starts_with("x-rewrite")
        && !name.starts_with("proxy-")
}

fn path_fits(path: &str) -> bool {
    path.starts_with('/')
        && !path.contains("//")
        && !path.split('/').any(|part| part == "." || part == "..")
        && token(path, "/.-_:")
}

fn format(all: &mut Members) -> Option<Format> {
    Some(match all.text("format")?.as_str() {
        "json" => Format::Json,
        "xml" => Format::Xml,
        "columns" => Format::Columns(usize::try_from(all.number("columns")?).ok()?),
        "fixed" => {
            let fields = all.list("fields")?.into_iter().map(|one| {
                let mut one = Members::of(one)?;
                let name = one.text("name")?;
                let width = usize::try_from(one.number("width")?).ok()?;
                one.done(Field { name, width }).filter(|f| f.width > 0)
            });
            let fields: Vec<Field> = fields.collect::<Option<_>>()?;
            unique(fields.iter().map(|one| one.name.as_str())).then_some(())?;
            Format::Fixed(fields)
        }
        _ => return None,
    })
}

fn value(mut all: Members, places: &mut Vec<String>) -> Option<Value> {
    let decimals = match all.text("amount_form")?.as_str() {
        "decimal" => true,
        "minor" => false,
        _ => return None,
    };
    let number = match all.text("amount_type")?.as_str() {
        "number" => true,
        "text" => false,
        _ => return None,
    };
    let destination = all.list("destination")?.into_iter().map(|one| match one {
        text @ Json::Text { .. } => string(text).map(Piece::Literal),
        other => {
            let mut other = Members::of(other)?;
            let at = other.text("at")?;
            other.done(Piece::At(at))
        }
    });
    let destination: Vec<Piece> = destination.collect::<Option<_>>()?;
    let joined = destination
        .windows(2)
        .any(|two| matches!(two, [Piece::At(_), Piece::At(_)]));
    let parted = destination.iter().skip(1).all(|piece| match piece {
        Piece::Literal(literal) => literal.contains(':'),
        Piece::At(_) => true,
    });
    if joined || !parted {
        return None;
    }
    let value = Value {
        amount: all.text("amount")?,
        decimals,
        number,
        currency: all.text("currency")?,
        reference: all.text("reference")?,
        destination,
        status: all.text("status")?,
    };
    let read = value.destination.iter().filter_map(|piece| match piece {
        Piece::At(place) => Some(place.clone()),
        Piece::Literal(_) => None,
    });
    let before = places.len();
    places.extend(read);
    let some = places.len() > before;
    places.extend([&value.amount, &value.currency, &value.reference].map(String::clone));
    all.done(value).filter(|_| some)
}

fn cash(mut all: Members, places: &mut Vec<String>) -> Option<Cash> {
    let cash = Cash {
        sender: all.text("sender")?,
        text: all.text("text")?,
        name: all.text("name")?,
        others: all.texts("others")?,
        template: all.text("template")?,
        status: all.text("status")?,
    };
    places.extend([cash.sender.clone(), cash.text.clone()]);
    let once = ["{amount}", "{currency}", "{reference}"]
        .iter()
        .all(|mark| cash.template.matches(mark).count() == 1);
    let names = cash.others.iter().chain([&cash.name]);
    let trimmed = names.clone().all(|one| one.trim() == one && one.is_ascii());
    let apart = unique(names.map(String::as_str));
    all.done(cash).filter(|_| once && trimmed && apart)
}

fn operation(one: Json) -> Option<Operation> {
    let mut all = Members::of(one)?;
    let name = Text::read(&all.text("name")?).ok()?;
    let (method, path) = (all.text("method")?, all.text("path")?);
    let format = format(&mut all)?;
    let answer = match all.maybe("answer") {
        None => None,
        Some(named) => Some(match string(named)?.as_str() {
            "json" => Format::Json,
            "xml" => Format::Xml,
            _ => return None,
        }),
    };
    let headers = all.texts("headers")?;
    let max_bytes = usize::try_from(all.number("max_bytes")?).ok()?;
    let most_count = i64::from(all.number("most_count")?);
    let most_amount = i64::from(all.number("most_amount")?);
    let hash_only = match all.text("record")?.as_str() {
        "full" => false,
        "hash" => true,
        _ => return None,
    };
    let mut places = all.texts("also")?;
    let kind = match (all.maybe("money"), all.maybe("cash")) {
        (Some(money), None) => Kind::Value(value(Members::of(money)?, &mut places)?),
        (None, Some(text)) => Kind::Text(cash(Members::of(text)?, &mut places)?),
        (None, None) => Kind::Enquiry,
        (Some(_), Some(_)) => return None,
    };
    let money = !matches!(kind, Kind::Enquiry);
    let fits = METHODS.contains(&method.as_str())
        && path_fits(&path)
        && headers.iter().all(|one| header_name(one, false))
        && unique(headers.iter().map(String::as_str))
        && unique(places.iter().map(String::as_str))
        && max_bytes > 0
        && most_count > 0
        && !(money && (hash_only || most_amount == 0));
    all.done(Operation {
        name,
        method,
        path,
        format,
        answer,
        headers,
        max_bytes,
        most_count,
        most_amount,
        hash_only,
        places,
        kind,
    })
    .filter(|_| fits)
}

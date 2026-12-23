// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reading and writing of messages in the JSON form of Protocol Buffers.

use kit_errors::{Failure, GeneralError};
use serde_json::{Map, Value};

/// The members of a JSON object.
pub type Object = Map<String, Value>;

/// The longest list that is read where the comment of the field states no other number.
pub const MAX_ITEMS: usize = 1000;

/// How a value is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    /// Whether a field that the message does not know is refused.
    strict: bool,
    /// The most entries of a list at this place.
    most: usize,
}

impl Reading {
    /// Of a request: refuses a field that the message does not know.
    pub const REQUEST: Self = Self {
        strict: true,
        most: MAX_ITEMS,
    };

    /// Of an answer or an event: ignores a field that the message does not know, so that an
    /// older reader takes what a newer sender has added.
    pub const ANSWER: Self = Self {
        strict: false,
        most: MAX_ITEMS,
    };

    const fn up_to(self, most: usize) -> Self {
        Self { most, ..self }
    }

    const fn inside(self) -> Self {
        self.up_to(MAX_ITEMS)
    }
}

/// The rule that a field breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// The field is needed and absent.
    Missing,
    /// The message has a field that its definition does not name.
    Unknown,
    /// The value does not have the form of its type.
    Form,
}

/// Why a message is refused: the field and the rule, never the content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Misfit {
    /// Name of the field; for an unknown field the name of the message.
    pub field: &'static str,
    /// The rule that is broken.
    pub rule: Rule,
}

impl From<Misfit> for Failure {
    /// `WLT-0002` with the name of the field.
    fn from(misfit: Misfit) -> Self {
        GeneralError::InvalidRequest {
            field: misfit.field,
        }
        .into()
    }
}

/// A type with one JSON form. Reading refuses every other form.
pub trait Wire: Sized {
    /// Reads a value as a request or as an answer.
    ///
    /// # Errors
    /// The rule that the value breaks; the caller names the field.
    fn decode(value: Value, reading: Reading) -> Result<Self, Misfit>;

    /// Reads a request, which must not have a field that is not known.
    ///
    /// # Errors
    /// The field that is missing, unknown or malformed.
    fn read(value: Value) -> Result<Self, Misfit> {
        Self::decode(value, Reading::REQUEST)
    }

    /// Reads an answer or an event, whose sender may know more fields.
    ///
    /// # Errors
    /// The field that is missing or malformed.
    fn accept(value: Value) -> Result<Self, Misfit> {
        Self::decode(value, Reading::ANSWER)
    }

    /// Writes the value in the form that `read` takes.
    fn write(&self) -> Value;

    /// What an absent field stands for; nothing where the field is needed.
    #[must_use]
    fn absent() -> Option<Self> {
        None
    }

    /// Whether the field is left out when the message is written.
    fn is_absent(&self) -> bool {
        false
    }
}

/// A value that breaks the form of its type. The field is filled in by [`Fields::take`].
pub(crate) const MALFORMED: Misfit = Misfit {
    field: "",
    rule: Rule::Form,
};

/// The JSON name of a field: `account_id` becomes `accountId`.
fn json_name(field: &str) -> String {
    let mut name = String::with_capacity(field.len());
    let mut capital = false;
    for letter in field.trim_start_matches("r#").chars() {
        if letter == '_' {
            capital = true;
        } else if capital {
            name.extend(letter.to_uppercase());
            capital = false;
        } else {
            name.push(letter);
        }
    }
    name
}

/// The value of a field of a written message, by its name in the definition.
#[cfg(any(feature = "suite", feature = "fake"))]
pub(crate) fn member<'a>(message: &'a Value, field: &str) -> Option<&'a Value> {
    message.get(json_name(field))
}

/// The fields of a message that is being read.
pub struct Fields {
    message: &'static str,
    object: Object,
    reading: Reading,
}

impl Fields {
    /// Opens a message.
    ///
    /// # Errors
    /// `Form` for anything but an object.
    pub fn open(message: &'static str, value: Value, reading: Reading) -> Result<Self, Misfit> {
        match value {
            Value::Object(object) => Ok(Self {
                message,
                object,
                reading: reading.inside(),
            }),
            _ => Err(MALFORMED),
        }
    }

    /// Takes one field out.
    ///
    /// # Errors
    /// `Missing` for a needed field, or the rule that its value breaks.
    pub fn take<T: Wire>(&mut self, field: &'static str) -> Result<T, Misfit> {
        self.take_up_to(field, MAX_ITEMS)
    }

    /// Takes out a list that may have this many entries.
    ///
    /// # Errors
    /// `Missing` for a needed field, or the rule that its value breaks.
    pub fn take_up_to<T: Wire>(&mut self, field: &'static str, most: usize) -> Result<T, Misfit> {
        let Some(value) = self.object.remove(&json_name(field)) else {
            let rule = Rule::Missing;
            return T::absent().ok_or(Misfit { field, rule });
        };
        T::decode(value, self.reading.up_to(most)).map_err(|inner| Misfit {
            field: if inner.field.is_empty() {
                field
            } else {
                inner.field
            },
            rule: inner.rule,
        })
    }

    /// How the fields are read.
    #[must_use]
    pub const fn reading(&self) -> Reading {
        self.reading
    }

    /// Takes the only field of a choice between these.
    ///
    /// # Errors
    /// `Missing` without a field, `Form` for several, and `Unknown` if a request has another.
    pub fn choice(mut self, known: &[&str]) -> Result<(String, Value), Misfit> {
        let field = self.message;
        if !self.reading.strict {
            let is_known = |name: &str| known.iter().any(|field| is_field(name, field));
            self.object.retain(|name, _| is_known(name));
        }
        let mut members = self.object.into_iter();
        let first = members.next().ok_or(Misfit {
            field,
            rule: Rule::Missing,
        })?;
        match members.next() {
            None => Ok(first),
            Some(_) => Err(Misfit {
                field,
                rule: Rule::Form,
            }),
        }
    }

    /// Ends the reading.
    ///
    /// # Errors
    /// `Unknown` if a request has a field left that nobody has asked for.
    pub fn close(&self) -> Result<(), Misfit> {
        if self.object.is_empty() || !self.reading.strict {
            return Ok(());
        }
        Err(Misfit {
            field: self.message,
            rule: Rule::Unknown,
        })
    }
}

/// The fields of a message that is being written.
#[derive(Default)]
pub struct Writer(Object);

impl Writer {
    /// Adds one field, unless its value stands for an absent one.
    #[must_use]
    pub fn put<T: Wire>(mut self, field: &'static str, value: &T) -> Self {
        if !value.is_absent() {
            self.0.insert(json_name(field), value.write());
        }
        self
    }

    /// The finished message.
    #[must_use]
    pub fn close(self) -> Value {
        Value::Object(self.0)
    }
}

/// Whether the JSON name of a choice belongs to this field.
#[doc(hidden)]
#[must_use]
pub fn is_field(name: &str, field: &str) -> bool {
    name == json_name(field)
}

/// A message with only this field, written also when its value stands for an absent one.
#[doc(hidden)]
#[must_use]
pub fn chosen<T: Wire>(field: &str, value: &T) -> Value {
    Value::Object(Object::from_iter([(json_name(field), value.write())]))
}

impl<T: Wire> Wire for Option<T> {
    fn decode(value: Value, reading: Reading) -> Result<Self, Misfit> {
        T::decode(value, reading).map(Some)
    }

    fn write(&self) -> Value {
        self.as_ref().map_or(Value::Null, T::write)
    }

    fn absent() -> Option<Self> {
        Some(None)
    }

    fn is_absent(&self) -> bool {
        self.is_none()
    }
}

impl<T: Wire> Wire for Vec<T> {
    fn decode(value: Value, reading: Reading) -> Result<Self, Misfit> {
        match value {
            Value::Array(items) if items.len() <= reading.most => {
                let read = |item| T::decode(item, reading.inside());
                items.into_iter().map(read).collect()
            }
            _ => Err(MALFORMED),
        }
    }

    fn write(&self) -> Value {
        self.iter().map(T::write).collect()
    }

    fn absent() -> Option<Self> {
        Some(Self::new())
    }

    fn is_absent(&self) -> bool {
        self.is_empty()
    }
}

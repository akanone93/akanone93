// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! How a Rust type becomes the members of an object and back. One table for each type gives both
//! directions, so writer and reader cannot differ.

use alloc::string::String;
use alloc::vec::Vec;

use crate::words::Word;
use crate::{Object, Refusal, Value};

/// Only this library can make one. Without it no other crate can call the functions of
/// [`Members`], and so none can get a content out of a payload that nobody has checked.
#[derive(Clone, Copy)]
pub struct Inside(());

pub(crate) const INSIDE: Inside = Inside(());

/// The members of one type. Not public by name, so that no other crate can add a type.
pub trait Members: Sized {
    /// Adds every member of the type.
    #[doc(hidden)]
    fn put(&self, into: &mut Object, inside: Inside) -> Result<(), Refusal>;
    /// Takes every member of the type; refuses if one is missing or has a wrong value.
    #[doc(hidden)]
    fn take(from: &mut Object, inside: Inside) -> Result<Self, Refusal>;
}

/// One member.
pub(crate) trait Field: Sized {
    fn put(&self, name: &str, into: &mut Object) -> Result<(), Refusal>;
    fn take(name: &str, from: &mut Object) -> Result<Self, Refusal>;
}

impl<W: Word> Field for W {
    fn put(&self, name: &str, into: &mut Object) -> Result<(), Refusal> {
        into.put(name, Value::Text(self.write()))
    }

    fn take(name: &str, from: &mut Object) -> Result<Self, Refusal> {
        match from.take(name) {
            Some(Value::Text(text)) => W::read(&text),
            Some(Value::List(_)) | None => Err(Refusal::Content),
        }
    }
}

/// A member that the documents allow to be empty. The canonical form has no empty value, so the
/// member is then left out.
impl<W: Word> Field for Option<W> {
    fn put(&self, name: &str, into: &mut Object) -> Result<(), Refusal> {
        self.as_ref().map_or(Ok(()), |word| word.put(name, into))
    }

    fn take(name: &str, from: &mut Object) -> Result<Self, Refusal> {
        match from.take(name) {
            None => Ok(None),
            Some(Value::Text(text)) => W::read(&text).map(Some),
            Some(Value::List(_)) => Err(Refusal::Content),
        }
    }
}

impl<W: Word> Field for Vec<W> {
    fn put(&self, name: &str, into: &mut Object) -> Result<(), Refusal> {
        into.put(
            name,
            Value::List(self.iter().map(W::write).collect::<Vec<String>>()),
        )
    }

    fn take(name: &str, from: &mut Object) -> Result<Self, Refusal> {
        match from.take(name) {
            Some(Value::List(texts)) => texts.iter().map(|text| W::read(text)).collect(),
            Some(Value::Text(_)) | None => Err(Refusal::Content),
        }
    }
}

/// Declares a type with its members: name in the statement, name in Rust, type.
macro_rules! members {
    ($(#[$doc:meta])* $vis:vis struct $name:ident {
        $($(#[$member_doc:meta])* $wire:literal $member:ident: $type:ty,)+
    }) => {
        $(#[$doc])*
        #[derive(Clone, PartialEq, Eq)]
        $vis struct $name {
            $($(#[$member_doc])* $vis $member: $type,)+
        }

        impl $crate::members::Members for $name {
            fn put(
                &self, into: &mut $crate::Object, _: $crate::members::Inside,
            ) -> Result<(), $crate::Refusal> {
                $($crate::members::Field::put(&self.$member, $wire, into)?;)+
                Ok(())
            }

            fn take(
                from: &mut $crate::Object, _: $crate::members::Inside,
            ) -> Result<Self, $crate::Refusal> {
                Ok(Self { $($member: $crate::members::Field::take($wire, from)?,)+ })
            }
        }
    };
}

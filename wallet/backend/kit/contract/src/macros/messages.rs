// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Messages, codes, choices and events.

/// Declares messages: a struct with public fields, read and written field by field. Its `Debug`
/// shows only the name, because a message can hold data of a person. A number in brackets behind
/// a list is the most entries that it can have.
#[macro_export]
macro_rules! message {
    ($($(#[$meta:meta])* pub struct $name:ident {
        $($(#[$about:meta])* $field:ident: $kind:ty $([$most:literal])?,)*
    })+) => {$(
        $(#[$meta])*
        #[derive(Clone, PartialEq, Eq)]
        pub struct $name {
            $($(#[$about])* pub $field: $kind,)*
        }

        impl ::core::fmt::Debug for $name {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                f.debug_struct(stringify!($name)).finish_non_exhaustive()
            }
        }

        impl $crate::Wire for $name {
            fn decode(
                value: $crate::Value,
                reading: $crate::Reading,
            ) -> ::core::result::Result<Self, $crate::Misfit> {
                #[allow(unused_mut, reason = "a message can be without fields")]
                let mut fields = $crate::Fields::open(stringify!($name), value, reading)?;
                let message = Self {
                    $($field: $crate::take!(fields, $field $([$most])?),)*
                };
                fields.close()?;
                Ok(message)
            }

            fn write(&self) -> $crate::Value {
                $crate::Writer::default()$(.put(stringify!($field), &self.$field))*.close()
            }
        }
    )+};
}

/// Takes one field of a message that is being read, for [`message!`](crate::message).
#[doc(hidden)]
#[macro_export]
macro_rules! take {
    ($fields:ident, $field:ident) => {
        $fields.take(stringify!($field))?
    };
    ($fields:ident, $field:ident [$most:literal]) => {
        $fields.take_up_to(stringify!($field), $most)?
    };
}

/// Declares codes: an enumeration whose variants have one name in a message and one in the
/// documents and the database. A name that is not declared is refused.
#[macro_export]
macro_rules! codes {
    ($($(#[$meta:meta])* pub enum $name:ident {
        $($(#[$about:meta])* $variant:ident = $wire:literal, $code:literal;)+
    })+) => {$(
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $name { $($(#[$about])* $variant,)+ }

        impl $name {
            /// Every value.
            pub const ALL: &[Self] = &[$(Self::$variant),+];

            /// The code of the documents, as it stands in the database.
            #[must_use]
            pub const fn code(self) -> &'static str {
                match self { $(Self::$variant => $code,)+ }
            }

            /// The value of a code; nothing for a code that is not declared.
            #[must_use]
            pub fn of(code: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|value| value.code() == code)
            }
        }

        impl $crate::Wire for $name {
            fn decode(
                value: $crate::Value,
                _: $crate::Reading,
            ) -> ::core::result::Result<Self, $crate::Misfit> {
                match value.as_str() {
                    $(Some($wire) => Ok(Self::$variant),)+
                    _ => Err($crate::Misfit { field: "", rule: $crate::Rule::Form }),
                }
            }

            fn write(&self) -> $crate::Value {
                $crate::Value::from(match self { $(Self::$variant => $wire,)+ })
            }
        }
    )+};
}

/// Declares choices: an enumeration of which a message holds exactly one variant. None or
/// several are refused. Its `Debug` shows only the variant, because it can hold data of a person.
#[macro_export]
macro_rules! choice {
    ($($(#[$meta:meta])* pub enum $name:ident {
        $($(#[$about:meta])* $variant:ident($kind:ty) = $field:literal;)+
    })+) => {$(
        $(#[$meta])*
        #[derive(Clone, PartialEq, Eq)]
        pub enum $name { $($(#[$about])* $variant($kind),)+ }

        impl ::core::fmt::Debug for $name {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                let variant = match self { $(Self::$variant(_) => stringify!($variant),)+ };
                write!(f, "{}::{variant}(..)", stringify!($name))
            }
        }

        impl $crate::Wire for $name {
            fn decode(
                value: $crate::Value,
                reading: $crate::Reading,
            ) -> ::core::result::Result<Self, $crate::Misfit> {
                let fields = $crate::Fields::open(stringify!($name), value, reading)?;
                let reading = fields.reading();
                let (name, value) = fields.choice(&[$($field),+])?;
                $(if $crate::is_field(&name, $field) {
                    return <$kind as $crate::Wire>::decode(value, reading).map(Self::$variant);
                })+
                Err($crate::Misfit { field: stringify!($name), rule: $crate::Rule::Unknown })
            }

            /// Always writes the chosen field, also when its value stands for an absent one.
            fn write(&self) -> $crate::Value {
                match self {
                    $(Self::$variant(value) => $crate::chosen($field, value),)+
                }
            }
        }
    )+};
}

/// Declares the events of a module, each by its type with the major version. A type that is not
/// declared is no error: a receiver acknowledges and ignores it. The same holds for a field that
/// a newer sender has added.
#[macro_export]
macro_rules! events {
    ($(#[$meta:meta])* pub enum $name:ident {
        $($(#[$about:meta])* $variant:ident($data:ty) = $kind:literal;)+
    }) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum $name { $($(#[$about])* $variant($data),)+ }

        impl $crate::EventSet for $name {
            const KINDS: &'static [&'static str] = &[$($kind),+];

            fn kind(&self) -> &'static str {
                match self { $(Self::$variant(_) => $kind,)+ }
            }

            fn data(&self) -> $crate::Value {
                match self { $(Self::$variant(data) => $crate::Wire::write(data),)+ }
            }

            fn read(
                kind: &str,
                data: $crate::Value,
            ) -> ::core::result::Result<Option<Self>, $crate::Misfit> {
                match kind {
                    $($kind => $crate::Wire::accept(data).map(|data| Some(Self::$variant(data))),)+
                    _ => Ok(None),
                }
            }
        }
    };
}

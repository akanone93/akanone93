// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What can stand in a record. Only types of the classes public and internal can.

use kit_class::Class;
use kit_contract::EntityRef;
use kit_errors::Code;
use proofs::{Value, Word as _};

mod sealed {
    pub trait Sealed {}
}

/// A type that can stand in a record. It is closed: no type of another crate, so no value of a
/// person and no secret, can be added.
pub trait Told: sealed::Sealed {
    /// The class of every value of the type.
    const CLASS: Class;

    /// The member of the canonical object; nothing for no value.
    #[doc(hidden)]
    fn told(&self) -> Option<Value>;
}

/// Declares that a type has a class and can be told.
macro_rules! told {
    ($type:ty, $class:ident, |$value:ident| $body:expr) => {
        impl $crate::field::Sealing for $type {}

        impl $crate::Told for $type {
            const CLASS: kit_class::Class = kit_class::Class::$class;

            fn told(&self) -> Option<proofs::Value> {
                let $value = self;
                $body
            }
        }
    };
}
pub(crate) use sealed::Sealed as Sealing;
pub(crate) use told;

pub(crate) fn text(value: impl Into<String>) -> Value {
    Value::Text(value.into())
}

/// A wrapper, because the class of a type of another crate is declared here.
macro_rules! foreign {
    ($name:ident($inner:ty), |$value:ident| $body:expr) => {
        #[derive(Clone, Debug)]
        pub(crate) struct $name(pub(crate) $inner);

        told!($name, Internal, |wrapped| {
            let $value = &wrapped.0;
            $body
        });
    };
}

foreign!(Entity(EntityRef), |id| Some(text(id.to_string())));
foreign!(Outcome(Code), |code| Some(text(code.to_string())));
foreign!(Number(u64), |number| Some(text(number.write())));
foreign!(TraceBytes([u8; 16]), |bytes| Some(text(hex(bytes))));

impl<T: Told> Sealing for Option<T> {}

impl<T: Told> Told for Option<T> {
    const CLASS: Class = T::CLASS;

    fn told(&self) -> Option<Value> {
        self.as_ref().and_then(Told::told)
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    use core::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        // Writing into a text cannot fail.
        let _ = write!(text, "{byte:02x}");
        text
    })
}

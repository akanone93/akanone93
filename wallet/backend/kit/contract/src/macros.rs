// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the generated files and the error enumerations are made of.

/// Declares messages: a struct with public fields, read and written field by field. Its `Debug`
/// shows only the name, because a message can hold data of a person.
#[macro_export]
macro_rules! message {
    ($($(#[$meta:meta])* pub struct $name:ident {
        $($(#[$about:meta])* $field:ident: $kind:ty,)*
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
            fn read(value: $crate::Value) -> ::core::result::Result<Self, $crate::Misfit> {
                #[allow(unused_mut, reason = "a message can be without fields")]
                let mut fields = $crate::Fields::open(stringify!($name), value)?;
                let message = Self { $($field: fields.take(stringify!($field))?,)* };
                fields.close()?;
                Ok(message)
            }

            fn write(&self) -> $crate::Value {
                $crate::Writer::default()$(.put(stringify!($field), &self.$field))*.close()
            }
        }
    )+};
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
            fn read(value: $crate::Value) -> ::core::result::Result<Self, $crate::Misfit> {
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
/// several are refused.
#[macro_export]
macro_rules! choice {
    ($($(#[$meta:meta])* pub enum $name:ident {
        $($(#[$about:meta])* $variant:ident($kind:ty) = $field:literal;)+
    })+) => {$(
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum $name { $($(#[$about])* $variant($kind),)+ }

        impl $crate::Wire for $name {
            fn read(value: $crate::Value) -> ::core::result::Result<Self, $crate::Misfit> {
                let (name, value) = $crate::Fields::open(stringify!($name), value)?.choice()?;
                $(if $crate::is_field(&name, $field) {
                    return <$kind as $crate::Wire>::read(value).map(Self::$variant);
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
/// declared is no error: a receiver acknowledges and ignores it.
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
                    $($kind => $crate::Wire::read(data).map(|data| Some(Self::$variant(data))),)+
                    _ => Ok(None),
                }
            }
        }
    };
}

/// Declares the interface of a module: its trait and the door that calls it by name.
#[macro_export]
macro_rules! interface {
    ($(#[$meta:meta])* pub trait $api:ident, $door:ident, $error:ty, $table:ident {
        $($(#[$about:meta])* $name:literal fn $method:ident($request:ty) -> $answer:ty;)+
    }) => {
        $(#[$meta])*
        pub trait $api: Send + Sync {
            $(
                $(#[$about])*
                fn $method(
                    &self,
                    call: &$crate::Call,
                    request: $request,
                ) -> impl ::core::future::Future<
                    Output = ::core::result::Result<$answer, $crate::Refusal<$error>>,
                > + Send;
            )+
        }

        /// The interface called by name with JSON, over any implementation.
        pub struct $door<T>(pub T);

        impl<T: $api> $crate::Door for $door<T> {
            fn operations(&self) -> &'static [$crate::Operation] {
                $table
            }

            async fn call(
                &self,
                call: &$crate::Call,
                operation: &str,
                request: $crate::Value,
            ) -> ::core::result::Result<$crate::Value, $crate::Refused> {
                let declared = $crate::Operation::find($table, operation)?;
                declared.admit(call)?;
                $(if declared.name == $name {
                    return $crate::through(request, |q| self.0.$method(call, q)).await;
                })+
                Err($crate::Operation::unknown().into())
            }
        }
    };
}

/// Declares the errors of a module: one variant for each code of its document, with class and
/// advice on repeating as kit-errors defines them, and the next step where one helps. A variant
/// can carry values; they reach the caller beside the code. A code that the register gives
/// values is written as a call, such as `limit_per_payment(largest)`.
///
/// The second name is the generated enumeration of codes in `kit-errors`, so that a code of
/// another module or an unregistered one does not compile. Behind `passes` stand the errors of
/// the modules below, which this module hands on with their values.
#[macro_export]
macro_rules! module_errors {
    ($(#[$meta:meta])* pub enum $name:ident($codes:ty) $(passes $($below:ty),+)? {
        $($(#[$about:meta])* $variant:ident $({ $($field:ident: $kind:ty),+ $(,)? })? =
            $code:ident $(($($value:ident),+))?, $class:ident,
            $retry:ident $(($after:expr))? $(, $step:literal)?;)+
    }) => {
        $(#[$meta])*
        #[derive(Clone, PartialEq, Eq)]
        pub enum $name {
            $($(#[$about])* $variant $({ $(#[doc = "Value for the caller."] $field: $kind),+ })?,)+
        }

        impl ::core::fmt::Display for $name {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                let code = $crate::registry::code(self);
                write!(f, "{code} {}", code.reason())
            }
        }

        impl ::core::fmt::Debug for $name {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                ::core::fmt::Display::fmt(self, f)
            }
        }

        impl ::core::error::Error for $name {}

        impl $crate::registry::ModuleError for $name {
            type Code = $codes;

            fn statement(&self) -> $crate::registry::Statement<$codes> {
                match self {
                    $(
                        #[allow(unused_variables, reason = "not every value is one of the register")]
                        Self::$variant { $($($field),+)? } => $crate::registry::Statement {
                            code: <$codes>::$code $(($(::core::clone::Clone::clone($value)),+))?,
                            class: $crate::registry::Class::$class,
                            retry: $crate::registry::Retry::$retry $(($after))?,
                            next_step: $crate::registry::step(&[$($step)?]),
                        },
                    )+
                }
            }
        }

        impl $crate::ContractError for $name {
            fn codes() -> Vec<$crate::registry::Code> {
                let names = [$(stringify!($code)),+];
                let own = |code: &&$crate::registry::Code| {
                    names.iter().any(|name| $crate::registry::is_named(**code, name))
                };
                <$codes>::ALL.iter().filter(own).copied().collect()
            }

            fn documented() -> &'static [$crate::registry::Code] {
                <$codes>::ALL
            }

            fn build(
                code: $crate::registry::Code,
                values: $crate::Object,
            ) -> ::core::result::Result<Option<Self>, $crate::Misfit> {
                if !<$codes>::ALL.contains(&code) {
                    return Ok(None);
                }
                let values = $crate::Value::Object(values);
                #[allow(unused_mut, reason = "an error can be without values")]
                let mut fields = $crate::Fields::open(stringify!($name), values)?;
                $(if $crate::registry::is_named(code, stringify!($code)) {
                    let error = Self::$variant { $($($field: fields.take(stringify!($field))?),+)? };
                    fields.close()?;
                    return Ok(Some(error));
                })+
                Ok(None)
            }

            #[allow(unused_variables, reason = "a module can be without one below")]
            fn below(
                code: $crate::registry::Code,
                values: $crate::Object,
            ) -> ::core::result::Result<Option<$crate::Refused>, $crate::Misfit> {
                $($(
                    if let Some(error) = <$below as $crate::ContractError>::build(code, values.clone())? {
                        return Ok(Some($crate::Refused::of(error)));
                    }
                    if let Some(refused) = <$below as $crate::ContractError>::below(code, values.clone())? {
                        return Ok(Some(refused));
                    }
                )+)?
                Ok(None)
            }

            fn details(&self) -> $crate::Object {
                #[allow(unused_mut, reason = "an error can be without values")]
                let mut object = $crate::Object::new();
                match self {
                    $(Self::$variant { $($($field),+)? } => {
                        $($($crate::detail(&mut object, stringify!($field), $field);)+)?
                    })+
                }
                object
            }
        }
    };
}

/// Declares the fake of an interface: every operation answers from a [`Script`](crate::Script).
/// The crate of the interface has the constants `OPERATIONS` and `CASES`.
#[cfg(feature = "fake")]
#[macro_export]
macro_rules! fake {
    ($(#[$meta:meta])* pub struct $fake:ident for $module:ident: $api:ident($error:ident);
        $($name:literal fn $method:ident($request:ident) -> $answer:ident;)+
    ) => {
        $(#[$meta])*
        pub struct $fake($crate::Script);

        impl $fake {
            /// A fake that answers from this script. The form is that of `cases.json`.
            ///
            /// # Errors
            /// The place at which the script cannot be read.
            pub fn new(script: &str) -> ::core::result::Result<Self, $crate::ScriptFault> {
                $crate::Script::read(script, $module::OPERATIONS).map(Self)
            }

            /// A fake that answers with the samples of the module for one situation.
            ///
            /// # Errors
            /// The place at which the samples cannot be read.
            pub fn samples(given: &str) -> ::core::result::Result<Self, $crate::ScriptFault> {
                $crate::Script::read($module::CASES, $module::OPERATIONS)
                    .map(|script| Self(script.only(given)))
            }

            /// The names of the operations that were carried out, in their order. A repeat with
            /// the same key is not carried out again.
            #[must_use]
            pub fn carried_out(&self) -> Vec<String> {
                self.0.carried_out()
            }
        }

        impl $module::$api for $fake {
            $(fn $method(
                &self,
                call: &$crate::Call,
                request: $module::$request,
            ) -> impl ::core::future::Future<
                Output = ::core::result::Result<$module::$answer, $crate::Refusal<$module::$error>>,
            > + Send {
                ::core::future::ready(self.0.answer(call, $name, &request))
            })+
        }
    };
}

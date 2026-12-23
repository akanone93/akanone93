// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The errors of a module.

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
                let reading = $crate::Reading::REQUEST;
                #[allow(unused_mut, reason = "an error can be without values")]
                let mut fields = $crate::Fields::open(stringify!($name), values, reading)?;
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

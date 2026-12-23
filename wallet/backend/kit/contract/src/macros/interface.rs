// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The interface of a module, and its fake.

/// Declares an interface: its operations as types in the module `op`, its trait, and the door
/// that calls it by name. The first word of a line is the effect of the operation; it fixes the
/// form of the function:
///
/// - `reads`: `fn(&self, ctx, admitted, request) -> Result<Answer, Refusal<E>>`;
/// - `writes`: `fn(&self, tx, admitted, request) -> Result<Answer, Refusal<E>>`, inside the
///   transaction of the caller;
/// - `acts`: `fn(&self, ctx, admitted, request) -> Result<Answer, Halt<E>>`, whose result can be
///   unknown;
/// - `commits`: the same with a fourth part, the changes of the caller that become final
///   together with the answer ([`CommitWith`](crate::CommitWith)).
#[macro_export]
macro_rules! interface {
    ($(#[$meta:meta])* pub trait $api:ident, $door:ident, $error:ty {
        $($(#[$about:meta])* $effect:ident $op:ident($declared:expr)
            fn $method:ident($request:ty) -> $answer:ty;)+
    }) => {
        /// Every operation as a type, for [`Admitted`]($crate::Admitted).
        pub mod op {
            $(
                #[doc = concat!("The operation `", stringify!($op), "`.")]
                #[derive(Clone, Copy, Debug)]
                pub enum $op {}
            )+
        }

        $(
            impl $crate::Declared for op::$op {
                const OPERATION: &'static $crate::Operation = &$declared;
                type Request = $request;
                type Answer = $answer;
            }
        )+

        /// The declaration of every operation.
        pub const OPERATIONS: &[$crate::Operation] = &[$($declared),+];

        $(#[$meta])*
        pub trait $api: Send + Sync {
            /// The database that the implementation needs from its caller.
            type Store: $crate::Store;

            $($crate::interface_function! {
                $effect $(#[$about])* fn $method(op::$op, $request) -> $answer, $error
            })+
        }

        /// The interface called by name with JSON, over an implementation without a database.
        pub struct $door<T>(pub T);

        impl<T: $api<Store = $crate::NoStore>> $crate::Door for $door<T> {
            fn operations(&self) -> &'static [$crate::Operation] {
                OPERATIONS
            }

            // Written out, so that the future is known to be `Send` wherever it is held.
            fn call(
                &self,
                call: &$crate::Call,
                operation: &str,
                request: $crate::Body,
            ) -> impl ::core::future::Future<
                Output = ::core::result::Result<$crate::Body, $crate::Halted>,
            > + Send {
                async move {
                    $(if operation == <op::$op as $crate::Declared>::OPERATION.name {
                        let (admitted, request) = $crate::enter::<op::$op>(call, request)?;
                        let answer = $crate::interface_call! {
                            $effect self.0, $method(&mut (), &admitted, request)
                        };
                        return Ok($crate::leave(&answer));
                    })+
                    Err($crate::unknown_operation())
                }
            }
        }
    };
}

/// Calls one function of an interface by the effect of its operation, without changes of the
/// caller.
#[doc(hidden)]
#[macro_export]
macro_rules! interface_call {
    (commits $this:expr, $method:ident($($part:expr),+)) => {
        $this.$method($($part),+, &()).await?
    };
    ($effect:ident $this:expr, $method:ident($($part:expr),+)) => {
        $this.$method($($part),+).await?
    };
}

/// One function of an interface, by the effect of its operation.
#[doc(hidden)]
#[macro_export]
macro_rules! interface_function {
    (reads $(#[$about:meta])* fn $method:ident($op:ty, $request:ty) -> $answer:ty, $error:ty) => {
        $(#[$about])*
        fn $method(
            &self,
            ctx: &mut <Self::Store as $crate::Store>::Context,
            admitted: &$crate::Admitted<$op>,
            request: $request,
        ) -> impl ::core::future::Future<
            Output = ::core::result::Result<$answer, $crate::Refusal<$error>>,
        > + Send;
    };
    (writes $(#[$about:meta])* fn $method:ident($op:ty, $request:ty) -> $answer:ty, $error:ty) => {
        $(#[$about])*
        fn $method(
            &self,
            tx: &mut <Self::Store as $crate::Store>::Transaction<'_>,
            admitted: &$crate::Admitted<$op>,
            request: $request,
        ) -> impl ::core::future::Future<
            Output = ::core::result::Result<$answer, $crate::Refusal<$error>>,
        > + Send;
    };
    (acts $(#[$about:meta])* fn $method:ident($op:ty, $request:ty) -> $answer:ty, $error:ty) => {
        $(#[$about])*
        fn $method(
            &self,
            ctx: &mut <Self::Store as $crate::Store>::Context,
            admitted: &$crate::Admitted<$op>,
            request: $request,
        ) -> impl ::core::future::Future<
            Output = ::core::result::Result<$answer, $crate::Halt<$error>>,
        > + Send;
    };
    (commits $(#[$about:meta])* fn $method:ident($op:ty, $request:ty) -> $answer:ty, $error:ty) => {
        $(#[$about])*
        fn $method<W: $crate::CommitWith<Self::Store, $answer>>(
            &self,
            ctx: &mut <Self::Store as $crate::Store>::Context,
            admitted: &$crate::Admitted<$op>,
            request: $request,
            with: &W,
        ) -> impl ::core::future::Future<
            Output = ::core::result::Result<$answer, $crate::Halt<$error>>,
        > + Send;
    };
}

/// Declares the fake of an interface: every operation answers from a [`Script`](crate::Script).
/// The place of the interface has `op` and `OPERATIONS`, as [`interface!`](crate::interface)
/// makes them, and `CASES`.
#[cfg(feature = "fake")]
#[macro_export]
macro_rules! fake {
    ($(#[$meta:meta])* pub struct $fake:ident for $module:ident $(:: $inner:ident)*: $api:ident($error:ty);
        $($effect:ident $op:ident fn $method:ident($request:ty) -> $answer:ty;)+
    ) => {
        $(#[$meta])*
        pub struct $fake<S = $crate::NoStore> {
            script: $crate::Script,
            store: ::core::marker::PhantomData<fn() -> S>,
        }

        impl $fake {
            /// A fake that answers from this script. The form is that of `cases.json`.
            ///
            /// # Errors
            /// The place at which the script cannot be read.
            pub fn new(script: &str) -> ::core::result::Result<Self, $crate::ScriptFault> {
                let script = $crate::Script::read(script, $module$(::$inner)*::OPERATIONS)?;
                Ok(Self { script, store: ::core::marker::PhantomData })
            }

            /// A fake that answers with the samples of the module for one situation.
            ///
            /// # Errors
            /// The place at which the samples cannot be read.
            pub fn samples(given: &str) -> ::core::result::Result<Self, $crate::ScriptFault> {
                let mut fake = Self::new($module$(::$inner)*::CASES)?;
                fake.script = fake.script.only(given);
                Ok(fake)
            }

            /// The same fake for callers with this store, such as an open transaction of
            /// `kit-db`. It answers the same and leaves the store alone.
            #[must_use]
            pub fn with_store<S: $crate::Commits>(self) -> $fake<S> {
                $fake { script: self.script, store: ::core::marker::PhantomData }
            }
        }

        impl<S: $crate::Store> $fake<S> {
            /// The names of the operations that were carried out, in their order. A repeat with
            /// the same key is not carried out again.
            #[must_use]
            pub fn carried_out(&self) -> Vec<String> {
                self.script.carried_out()
            }

            /// How many changes were carried out.
            #[must_use]
            pub fn effects(&self) -> usize {
                self.script.effects()
            }
        }

        const _: () = {
            use $module$(::$inner)*::*;

            impl<S: $crate::Commits> $module$(::$inner)*::$api for $fake<S> {
                type Store = S;

                $($crate::fake_function! {
                    $effect fn $method(op::$op, $request) -> $answer, $error
                })+
            }
        };
    };
}

/// One function of a fake, by the effect of its operation.
#[cfg(feature = "fake")]
#[doc(hidden)]
#[macro_export]
macro_rules! fake_function {
    (reads fn $method:ident($op:ty, $request:ty) -> $answer:ty, $error:ty) => {
        fn $method(
            &self,
            _: &mut <S as $crate::Store>::Context,
            admitted: &$crate::Admitted<$op>,
            request: $request,
        ) -> impl ::core::future::Future<
            Output = ::core::result::Result<$answer, $crate::Refusal<$error>>,
        > + Send {
            ::core::future::ready(self.script.answer(admitted, &request))
        }
    };
    (writes fn $method:ident($op:ty, $request:ty) -> $answer:ty, $error:ty) => {
        fn $method(
            &self,
            _: &mut <S as $crate::Store>::Transaction<'_>,
            admitted: &$crate::Admitted<$op>,
            request: $request,
        ) -> impl ::core::future::Future<
            Output = ::core::result::Result<$answer, $crate::Refusal<$error>>,
        > + Send {
            ::core::future::ready(self.script.answer(admitted, &request))
        }
    };
    (acts fn $method:ident($op:ty, $request:ty) -> $answer:ty, $error:ty) => {
        fn $method(
            &self,
            _: &mut <S as $crate::Store>::Context,
            admitted: &$crate::Admitted<$op>,
            request: $request,
        ) -> impl ::core::future::Future<
            Output = ::core::result::Result<$answer, $crate::Halt<$error>>,
        > + Send {
            ::core::future::ready(self.script.act(admitted, &request))
        }
    };
    (commits fn $method:ident($op:ty, $request:ty) -> $answer:ty, $error:ty) => {
        async fn $method<W: $crate::CommitWith<S, $answer>>(
            &self,
            ctx: &mut <S as $crate::Store>::Context,
            admitted: &$crate::Admitted<$op>,
            request: $request,
            with: &W,
        ) -> ::core::result::Result<$answer, $crate::Halt<$error>> {
            self.script.commit::<S, $op, $error, W>(ctx, admitted, &request, with).await
        }
    };
}

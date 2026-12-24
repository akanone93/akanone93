// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the owner of a call, callback or file implements in its own part. The module calls
//! no other module by any other way.
//!
//! The associated types stand for the messages of `proto/wallet/v1/connectors.proto` that
//! are named beside them.

use core::future::Future;

/// Owns stored calls.
pub trait CallOwner: Send + Sync {
    /// `ConnectorBuildContentRequest`.
    type BuildRequest: Send;
    /// `ConnectorBuildContentResponse`.
    type Content: Send;
    /// `ConnectorHandleResultRequest`.
    type Result: Send;
    /// Why the owner could not do it; the module asks again.
    type Failure: Send;

    /// Gives the content of a stored call for one attempt, or says that it is no longer
    /// wanted. It gives content of the same hash on every attempt.
    fn build_content(
        &self,
        request: Self::BuildRequest,
    ) -> impl Future<Output = Result<Self::Content, Self::Failure>> + Send;

    /// Stores a result. A repeat of the same result has no second effect.
    fn handle_result(
        &self,
        result: Self::Result,
    ) -> impl Future<Output = Result<(), Self::Failure>> + Send;
}

/// Owns callbacks.
pub trait CallbackHandler: Send + Sync {
    /// `ConnectorHandleCallbackRequest`.
    type Callback: Send;
    /// `ConnectorHandleCallbackResponse`.
    type Decision: Send;
    /// Why the owner could not do it; the callback waits.
    type Failure: Send;

    /// Stores a callback and returns the decision that an external system waits for.
    fn handle_callback(
        &self,
        callback: Self::Callback,
    ) -> impl Future<Output = Result<Self::Decision, Self::Failure>> + Send;
}

/// Owns the lines of files.
pub trait FileHandler: Send + Sync {
    /// `ConnectorHandleLinesRequest`.
    type Lines: Send;
    /// Why the owner could not do it; the same lines come again.
    type Failure: Send;

    /// Stores at most 500 lines with their positions. No line takes effect twice.
    fn handle_lines(
        &self,
        lines: Self::Lines,
    ) -> impl Future<Output = Result<(), Self::Failure>> + Send;
}

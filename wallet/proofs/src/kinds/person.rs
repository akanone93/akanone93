// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Statements about a person: session, PIN, line of the operator, software of a company.

codes! {
    /// The way by which a person reaches the cell.
    pub enum Channel {
        /// The app.
        App = "app",
        /// The line of an operator, with a page of plain text.
        Ussd = "ussd",
        /// The business portal.
        Business = "business",
        /// An interface for partners.
        Partner = "partner",
    }
}

codes! {
    /// What a PIN is asked for. It follows from the act.
    pub enum PinPurpose {
        /// A payment or another approval.
        Approve = "approve",
        /// A new PIN.
        Change = "change",
        /// The sign-in.
        SignIn = "sign_in",
        /// Private pages on USSD.
        View = "view",
    }
}

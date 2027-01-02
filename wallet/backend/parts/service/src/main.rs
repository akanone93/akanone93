// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program of the modules of the part `service` and of the modules of `staff` that serve
//! the same way: one process for each module, the module by its configuration, with its own
//! sign-in at the database. Where the other side of a port does not exist yet, the port
//! refuses.

mod accounts;
mod agent_notices;
mod agents;
mod around;
mod asked;
mod banks;
mod billers;
mod business;
mod cards;
mod feeds;
mod files;
mod gateway;
mod investments;
mod joined;
mod journeys;
mod lending;
mod loan_terms;
mod marketplace;
mod merchants;
mod messaging;
mod moving;
mod net;
mod news;
mod notices;
mod onboarding;
mod operating;
mod payments;
mod personal;
mod processor;
mod reports;
mod returns;
mod savings;
mod setup;
mod signed;
mod staffwork;
mod supporting;
mod texts;
mod transfers;

use std::process::ExitCode;

fn main() -> ExitCode {
    kit_program::run::main::<setup::Service>()
}

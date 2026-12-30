// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one order of the start of every program: configuration, abilities, keys, database, check
//! of the queries, then serve. A step that fails ends the program before the next one.

use std::process::ExitCode;

use kit_sandbox::{Rules, give_up};

/// Why a program did not start, without any value.
#[derive(Debug, thiserror::Error)]
pub enum StartFault {
    /// The configuration is refused.
    #[error("configuration: {0}")]
    Configuration(#[from] crate::config::ConfigFault),
    /// An ability cannot be given up.
    #[error("abilities: {0}")]
    Abilities(#[from] kit_sandbox::Fault),
    /// A key or a file of the installation cannot be used.
    #[error("keys: {0}")]
    Keys(&'static str),
    /// The database cannot be used.
    #[error("database: {0}")]
    Database(&'static str),
    /// A query does not fit the database.
    #[error("queries: {0}")]
    Queries(String),
    /// The applied migrations are not those the program was built with.
    #[error("migrations: {0}")]
    Migrations(String),
    /// A job of the register is missing or a job is not registered.
    #[error("jobs: {0}")]
    Jobs(#[from] crate::jobs::JobFault),
    /// The program cannot serve.
    #[error("serve: {0}")]
    Serve(&'static str),
}

/// One program. The steps are called in the order in which they stand here.
pub trait Program: Sized {
    /// The settings, validated completely, before anything else.
    ///
    /// # Errors
    /// The first setting that is refused.
    fn configure() -> Result<Self, StartFault>;

    /// What the program keeps.
    fn rules(&self) -> Rules;

    /// Keys and files, read after the abilities are given up, then the database, the check of
    /// its queries, and serving until the stop.
    ///
    /// # Errors
    /// The step that failed.
    fn serve(self) -> impl Future<Output = Result<(), StartFault>>;
}

fn start<P: Program>() -> Result<(), StartFault> {
    let program = P::configure()?;
    give_up(&program.rules())?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .map_err(|_| StartFault::Serve("the runtime"))?;
    runtime.block_on(program.serve())
}

/// The whole of `main`.
pub fn main<P: Program>() -> ExitCode {
    match start::<P>() {
        Ok(()) => ExitCode::SUCCESS,
        Err(fault) => {
            let mut out = std::io::stderr();
            drop(std::io::Write::write_fmt(
                &mut out,
                format_args!("{fault}\n"),
            ));
            ExitCode::FAILURE
        }
    }
}

/// Ends at the first signal to stop.
pub async fn stop_signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let terminate = signal(SignalKind::terminate());
    let interrupt = signal(SignalKind::interrupt());
    // Without the signals the program could not be stopped in order: it stops at once.
    let (Ok(mut terminate), Ok(mut interrupt)) = (terminate, interrupt) else {
        return;
    };
    tokio::select! {
        _ = terminate.recv() => {}
        _ = interrupt.recv() => {}
    }
}

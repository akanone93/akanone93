// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The file of a call. An unknown name, a missing or a doubled one is refused.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use configuration::institution::Setup;
use configuration::sign::Cell;
use kit_ids::{CellId, Instant};
use kit_money::Currency;
use kit_program::config::{ConfigFault, Settings};
use kit_program::part::hex;

use crate::Fault;

pub(crate) const SHARED: [&str; 4] = [
    "cell.id",
    "database.address",
    "database.name",
    "keys.folder",
];
const STATEMENTS: [&str; 4] = [
    "statements.folder",
    "statements.accounts",
    "statements.from",
    "statements.until",
];
const CELL: [&str; 10] = [
    "cell.environment",
    "cell.institution",
    "cell.code",
    "cell.legalName",
    "cell.country",
    "cell.currency",
    "cell.organisation",
    "database.administrator",
    "release.folder",
    "release.key",
];

/// One call: the database, and what the procedure needs besides.
#[derive(Clone, Debug)]
pub struct Plan {
    /// The cell.
    pub cell: String,
    /// Where the database server listens; only this machine.
    pub address: SocketAddr,
    /// The name of the database.
    pub database: String,
    /// Where the keys stand.
    pub keys: PathBuf,
    /// What only the creation of a cell needs.
    pub new: Option<New>,
}

/// Which statements are compared with the books.
#[derive(Clone, Debug)]
pub struct Outside {
    /// The folder with the files of the banks, as they came.
    pub folder: PathBuf,
    /// The accounts at the banks with the names of these banks in `settlement`.
    pub accounts: PathBuf,
    /// From this moment on the statements show every payment.
    pub from: Instant,
    /// Up to this one.
    pub until: Instant,
}

/// What a new cell is built from.
#[derive(Clone, Debug)]
pub struct New {
    /// The cell as every signature names it.
    pub cell: Cell,
    /// What the institution is.
    pub setup: Setup,
    /// The currency of its accounts.
    pub currency: Currency,
    /// The sign-in that creates the database. No later step uses it.
    pub administrator: String,
    /// The folder of the signed release.
    pub release: PathBuf,
    /// The public key of the release line, which the person who starts the call knows.
    pub release_line: Vec<u8>,
}

/// A name that stands in a statement without any escape.
fn plain(text: &str) -> bool {
    let mut signs = text.bytes();
    signs.next().is_some_and(|first| first.is_ascii_lowercase())
        && signs.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && text.len() <= 63
}

fn shared(settings: &Settings) -> Result<Plan, Fault> {
    let cell = settings.text("cell.id")?.to_owned();
    CellId::parse(&cell).map_err(|_| ConfigFault::Invalid("cell.id", "an ID of a cell"))?;
    let address = settings.address("database.address")?;
    if !address.ip().is_loopback() {
        return Err(Fault::Elsewhere);
    }
    let database = settings.text("database.name")?.to_owned();
    if !plain(&database) {
        let form = "small letters, digits and _";
        return Err(ConfigFault::Invalid("database.name", form).into());
    }
    Ok(Plan {
        cell,
        address,
        database,
        keys: settings.path("keys.folder")?,
        new: None,
    })
}

impl Plan {
    /// The settings that every call has.
    pub(crate) fn shared(settings: &Settings) -> Result<Self, Fault> {
        shared(settings)
    }

    /// The file of `cell create`.
    ///
    /// # Errors
    /// The first setting that is refused.
    pub fn cell(file: &Path) -> Result<Self, Fault> {
        let known: Vec<_> = SHARED.into_iter().chain(CELL).collect();
        let settings = Settings::load(file, &known)?;
        let plan = shared(&settings)?;
        let text = |name| settings.text(name).map(str::to_owned);
        let environment = text("cell.environment")?;
        if !["test", "live"].contains(&environment.as_str()) {
            return Err(ConfigFault::Invalid("cell.environment", "test or live").into());
        }
        let id = CellId::parse(&plan.cell)
            .map_err(|_| ConfigFault::Invalid("cell.id", "an ID of a cell"))?;
        let currency = Currency::parse(settings.text("cell.currency")?)
            .map_err(|_| ConfigFault::Invalid("cell.currency", "a currency"))?;
        let key = hex(settings.text("release.key")?).filter(|key| key.len() == 32);
        let release_line = key.ok_or(ConfigFault::Invalid("release.key", "a public key"))?;
        let administrator = text("database.administrator")?;
        if !plain(&administrator) {
            let form = "small letters, digits and _";
            return Err(ConfigFault::Invalid("database.administrator", form).into());
        }
        let new = New {
            cell: Cell {
                id,
                institution: text("cell.institution")?,
                environment,
            },
            setup: Setup {
                code: text("cell.code")?,
                legal_name: text("cell.legalName")?,
                country: text("cell.country")?,
                organisation_ref: text("cell.organisation")?,
            },
            currency,
            administrator,
            release: settings.path("release.folder")?,
            release_line,
        };
        Ok(Self {
            new: Some(new),
            ..plan
        })
    }

    /// The file of `cell compare`.
    ///
    /// # Errors
    /// The first setting that is refused.
    pub fn outside(file: &Path) -> Result<(Self, Outside), Fault> {
        let known: Vec<_> = SHARED.into_iter().chain(STATEMENTS).collect();
        let settings = Settings::load(file, &known)?;
        let moment = |name| {
            let found = Instant::parse(settings.text(name)?);
            found.map_err(|_| ConfigFault::Invalid(name, "a moment in UTC"))
        };
        let outside = Outside {
            folder: settings.path("statements.folder")?,
            accounts: settings.path("statements.accounts")?,
            from: moment("statements.from")?,
            until: moment("statements.until")?,
        };
        if outside.from >= outside.until {
            let form = "a moment after statements.from";
            return Err(ConfigFault::Invalid("statements.until", form).into());
        }
        Ok((shared(&settings)?, outside))
    }

    /// The file of `cell migrate` and `ledger prove`.
    ///
    /// # Errors
    /// The first setting that is refused.
    pub fn proof(file: &Path) -> Result<Self, Fault> {
        shared(&Settings::load(file, &SHARED)?)
    }
}

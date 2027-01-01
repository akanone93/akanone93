// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The configuration of the installation: read once from a file and the environment, validated
//! completely, refused if anything is unknown or invalid (`ARC-042`). A message names the key
//! or the line, never a value.
//!
//! The file holds lines `name = value`; a line that begins with `#` is a comment. The variable
//! `WALLET_SERVER_SHUTDOWN_GRACE` gives the setting `server.shutdownGrace`. A setting is given
//! in one place only.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

/// The largest configuration file.
const MOST: usize = 64 * 1024;
const PREFIX: &str = "WALLET_";

/// Why the configuration is refused.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ConfigFault {
    /// The file is missing, too large or not text.
    #[error("the configuration file cannot be read")]
    File,
    /// A line is not `name = value`.
    #[error("line {0} of the configuration is not `name = value`")]
    Line(usize),
    /// A line names a setting that this program does not have.
    #[error("line {0} of the configuration names an unknown setting")]
    UnknownLine(usize),
    /// A variable of the environment names none.
    #[error("the variable {0} names an unknown setting")]
    UnknownVariable(String),
    /// A setting is given twice.
    #[error("the setting {0} is given more than once")]
    Twice(&'static str),
    /// A setting is missing.
    #[error("the setting {0} is missing")]
    Missing(&'static str),
    /// A value is not allowed.
    #[error("the setting {0} is not allowed: {1}")]
    Invalid(&'static str, &'static str),
}

/// The settings of one program.
pub struct Settings(BTreeMap<&'static str, String>);

impl std::fmt::Debug for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.0.keys()).finish()
    }
}

fn variable(name: &str) -> String {
    let mut out = String::from(PREFIX);
    for c in name.chars() {
        if c == '.' {
            out.push('_');
            continue;
        }
        if c.is_ascii_uppercase() {
            out.push('_');
        }
        out.push(c.to_ascii_uppercase());
    }
    out
}

impl Settings {
    /// Reads the settings from the text of the file and the variables of the environment.
    ///
    /// # Errors
    /// See [`ConfigFault`].
    pub fn read(
        file: &str,
        variables: impl IntoIterator<Item = (String, String)>,
        known: &[&'static str],
    ) -> Result<Self, ConfigFault> {
        if file.len() > MOST {
            return Err(ConfigFault::File);
        }
        let mut found = BTreeMap::new();
        let mut put = |name: &'static str, value: &str| {
            if found.insert(name, value.trim().to_owned()).is_some() {
                return Err(ConfigFault::Twice(name));
            }
            Ok(())
        };
        for (number, line) in (1_usize..).zip(file.lines()) {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (name, value) = line.split_once('=').ok_or(ConfigFault::Line(number))?;
            let name = known.iter().find(|known| **known == name.trim());
            put(name.ok_or(ConfigFault::UnknownLine(number))?, value)?;
        }
        for (name, value) in variables {
            if !name.starts_with(PREFIX) {
                continue;
            }
            let found = known.iter().find(|known| variable(known) == name);
            let Some(known) = found else {
                return Err(ConfigFault::UnknownVariable(name));
            };
            put(known, &value)?;
        }
        Ok(Self(found))
    }

    /// Reads the file at `path` and the environment of the process.
    ///
    /// # Errors
    /// See [`ConfigFault`].
    #[expect(
        clippy::disallowed_methods,
        reason = "this is the configuration of the kit"
    )]
    pub fn load(path: &Path, known: &[&'static str]) -> Result<Self, ConfigFault> {
        let file = std::fs::read_to_string(path).map_err(|_| ConfigFault::File)?;
        let mut variables = Vec::new();
        for (name, value) in std::env::vars_os() {
            let Ok(name) = name.into_string() else {
                continue;
            };
            if name.starts_with(PREFIX) {
                let value = value.into_string().map_err(|_| ConfigFault::File)?;
                variables.push((name, value));
            }
        }
        Self::read(&file, variables, known)
    }

    /// The text of a setting that must be there and not empty.
    ///
    /// # Errors
    /// `Missing`.
    pub fn text(&self, name: &'static str) -> Result<&str, ConfigFault> {
        let found = self.0.get(name).map(String::as_str);
        let filled = found.filter(|value| !value.is_empty());
        filled.ok_or(ConfigFault::Missing(name))
    }

    /// An absolute path without a step upwards.
    ///
    /// # Errors
    /// `Missing` or `Invalid`.
    pub fn path(&self, name: &'static str) -> Result<PathBuf, ConfigFault> {
        let path = PathBuf::from(self.text(name)?);
        let plain = path
            .components()
            .all(|part| matches!(part, Component::RootDir | Component::Normal(_)));
        if path.is_absolute() && plain {
            Ok(path)
        } else {
            Err(ConfigFault::Invalid(name, "an absolute path without `..`"))
        }
    }

    /// An address as numbers with a port above zero; no names are looked up.
    ///
    /// # Errors
    /// `Missing` or `Invalid`.
    pub fn address(&self, name: &'static str) -> Result<SocketAddr, ConfigFault> {
        let address: Option<SocketAddr> = self.text(name)?.parse().ok();
        address
            .filter(|address| address.port() != 0)
            .ok_or(ConfigFault::Invalid(name, "an IP address with a port"))
    }

    /// An address of this machine.
    ///
    /// # Errors
    /// `Missing` or `Invalid`.
    pub fn local_address(&self, name: &'static str) -> Result<SocketAddr, ConfigFault> {
        let address = self.address(name)?;
        if address.ip().is_loopback() {
            Ok(address)
        } else {
            Err(ConfigFault::Invalid(name, "an address of this machine"))
        }
    }

    /// How far a clock may differ (`server.clockTolerance`), such as `1000ms`.
    ///
    /// # Errors
    /// `Invalid` outside 100 ms to 5 s.
    pub fn clock_tolerance(&self) -> Result<Duration, ConfigFault> {
        let name = "server.clockTolerance";
        let value = match self.0.get(name) {
            None => Some(1_000),
            Some(text) => text.strip_suffix("ms").and_then(|n| n.parse().ok()),
        };
        value
            .filter(|millis| (100..=5_000).contains(millis))
            .map(Duration::from_millis)
            .ok_or(ConfigFault::Invalid(name, "`100ms` to `5000ms`"))
    }

    /// Whole seconds such as `30s` within bounds; the default if not given.
    ///
    /// # Errors
    /// `Invalid`.
    pub fn seconds(
        &self,
        name: &'static str,
        default: u64,
        bounds: std::ops::RangeInclusive<u64>,
    ) -> Result<Duration, ConfigFault> {
        let value = match self.0.get(name) {
            None => Some(default),
            Some(text) => text.strip_suffix('s').and_then(|n| n.parse().ok()),
        };
        value
            .filter(|seconds| bounds.contains(seconds))
            .map(Duration::from_secs)
            .ok_or(ConfigFault::Invalid(
                name,
                "seconds such as `30s`, within bounds",
            ))
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The certificate authority of a simulated cell, made with the program `openssl`.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use kit_ids::{Clock as _, Instant, SystemClock};
use kit_request::{Home, Part};

use crate::release::Refused;

/// A certificate counts from five minutes ago to fifty minutes ahead. No program accepts one
/// that counts for more than an hour, so a cell that runs on renews them.
const BEFORE: i64 = 5 * 60_000;
const AFTER: i64 = 50 * 60_000;
/// What `openssl ca` needs to know.
const RULES: &str = "[ca]\ndefault_ca = own\n[own]\ndatabase = index\nserial = serial\nnew_certs_dir = .\n\
    default_md = sha256\npolicy = names\nunique_subject = no\n[names]\ncommonName = supplied\n";

/// A moment so many milliseconds from now, as `openssl` reads it.
fn moment(from_now: i64) -> Result<String, Refused> {
    let at = SystemClock.now().unix_millis().saturating_add(from_now);
    let text = Instant::from_unix_millis(at)?.to_string();
    let digits: String = text.chars().filter(char::is_ascii_digit).take(14).collect();
    Ok(format!("{digits}Z"))
}

#[expect(
    clippy::disallowed_types,
    reason = "a tool of the developer starts programs of his machine"
)]
fn openssl(folder: &Path, words: &[&str]) -> Result<(), Refused> {
    let done = std::process::Command::new("openssl")
        .args(words)
        .current_dir(folder)
        .stdin(Stdio::null())
        .output()?;
    if done.status.success() {
        Ok(())
    } else {
        Err(format!("openssl: {}", String::from_utf8_lossy(&done.stderr)).into())
    }
}

/// The authority of the cell in this folder.
pub(crate) struct Authority(PathBuf);

impl Authority {
    pub(crate) fn new(folder: PathBuf) -> Result<Self, Refused> {
        std::fs::create_dir_all(&folder)?;
        let make = "req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes \
            -keyout authority.key -out authority.pem -subj /CN=authority -sha256 -days 30";
        openssl(&folder, &make.split_whitespace().collect::<Vec<_>>())?;
        std::fs::write(folder.join("rules"), RULES)?;
        std::fs::write(folder.join("index"), "")?;
        Ok(Self(folder))
    }

    /// The certificate folder of one part, as its program reads it.
    pub(crate) fn issue(&self, home: Home, name: &str) -> Result<PathBuf, Refused> {
        let folder = self.0.join(name);
        std::fs::create_dir_all(&folder)?;
        let identity = home.identity(home.part);
        let extension = format!("subjectAltName=URI:{identity}\nbasicConstraints=CA:FALSE\n");
        std::fs::write(folder.join("names"), extension)?;
        let ask = "req -new -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes \
            -keyout own.key -out own.csr -subj /CN=end -sha256";
        openssl(&folder, &ask.split_whitespace().collect::<Vec<_>>())?;
        let sign = format!(
            "ca -batch -config rules -cert authority.pem -keyfile authority.key -create_serial \
             -notext -in {name}/own.csr -out {name}/own.pem -extfile {name}/names \
             -startdate {} -enddate {}",
            moment(0_i64.saturating_sub(BEFORE))?,
            moment(AFTER)?
        );
        openssl(&self.0, &sign.split_whitespace().collect::<Vec<_>>())?;
        let mut both = std::fs::read(folder.join("own.pem"))?;
        both.extend(std::fs::read(folder.join("own.key"))?);
        std::fs::copy(self.0.join("authority.pem"), folder.join("authority.pem"))?;
        std::fs::write(folder.join("withdrawn"), "")?;
        // In place in one step: the program reads it while it runs.
        std::fs::write(folder.join("new.pem"), both)?;
        std::fs::rename(folder.join("new.pem"), folder.join("identity.pem"))?;
        Ok(folder)
    }
}

/// The part as its certificate names it.
pub(crate) fn home(part: Part) -> Result<Home, Refused> {
    Ok(Home {
        cell: crate::release::cell()?.id,
        env: proofs::Env::Test,
        part,
    })
}

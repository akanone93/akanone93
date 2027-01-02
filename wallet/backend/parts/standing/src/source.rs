// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signed country pack and the newest snapshot of a program.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use configuration::calendar::Rest;
use configuration::checks::{self, Documents};
use configuration::pack::Pack;
use configuration::sign::{Cell, KeyList};
use configuration::values::Setting;
use configuration::{Compile, POLL_INTERVAL, Reader, Rulebook, Snapshot};
use kit_contract::Module;
use kit_ids::{BusinessZone, Clock, SystemClock};
use kit_program::alerts::Alerts;
use kit_program::config::{ConfigFault, Settings};
use kit_program::part::{Common, hex};
use kit_program::run::StartFault;

use proofs::{Env, Word as _};

use crate::following::Follower;

/// The settings of the file of a program that holds the snapshot.
pub const KEYS: [&str; 3] = ["pack.file", "pack.base", "configuration.address"];

/// The pause between two questions while the first snapshot is awaited.
const EAGER: Duration = Duration::from_millis(200);

/// The rules of movements belong to the engine; no other program makes them.
pub(crate) struct NoMovements;

impl Compile for NoMovements {
    fn compile(&self, _: &Documents) -> Result<Rulebook, String> {
        Ok(Rulebook::new())
    }
}

/// The lines `release-line <hex>`, `loosen-wait <seconds>` and `staff <signer> <key> <hex>`
/// of the file `trust`. Anything else, and anything twice, is refused.
fn trust(folder: &Path, cell: Cell) -> Option<KeyList> {
    let text = std::fs::read_to_string(folder.join("trust")).ok()?;
    let (mut release_line, mut wait, mut keys) = (None, None, BTreeMap::new());
    for line in text.lines().filter(|line| !line.is_empty()) {
        let words: Vec<&str> = line.split(' ').collect();
        let doubled = match words.as_slice() {
            ["release-line", key] => release_line.replace(hex(key)?).is_some(),
            ["loosen-wait", seconds] => wait.replace(seconds.parse().ok()?).is_some(),
            ["staff", signer, id, key] => {
                let of = ((*signer).to_owned(), (*id).to_owned());
                let key = hex(key)?;
                // One key for two persons would let one person sign twice.
                let shared = keys.values().any(|known| *known == key);
                keys.insert(of, key).is_some() || shared
            }
            _ => return None,
        };
        if doubled {
            return None;
        }
    }
    Some(KeyList {
        cell,
        keys,
        release_line: release_line?,
        loosen_wait: Duration::from_secs(wait?),
    })
}

fn signature(of: &Path) -> PathBuf {
    let mut name = of.as_os_str().to_owned();
    name.push(".sig");
    PathBuf::from(name)
}

/// The country pack, only with the signature of the release line beside each file.
fn pack(own: &Path, base: Option<&Path>, trust: &KeyList) -> Option<Pack> {
    let read = |file: &Path| {
        let text = std::fs::read_to_string(signature(file)).ok()?;
        Some((std::fs::read(file).ok()?, hex(text.trim_end_matches('\n'))?))
    };
    let own = read(own)?;
    let base = match base {
        Some(file) => Some(read(file)?),
        None => None,
    };
    let base = base.as_ref().map(|(b, s)| (b.as_slice(), s.as_slice()));
    Pack::load_signed((&own.0, &own.1), base, trust).ok()
}

/// What the file of the program says about the snapshot, before anything is asked.
pub struct Standing {
    files: Vec<PathBuf>,
    address: SocketAddr,
    reader: Arc<Reader>,
}

impl Standing {
    /// Reads the pack and the keys of trust of this program.
    ///
    /// # Errors
    /// A setting that is missing, or a pack without the signature of the release line.
    pub fn read(settings: &Settings, common: &Common) -> Result<Self, StartFault> {
        let own = settings.path("pack.file")?;
        let base = match settings.text("pack.base") {
            Ok(_) => Some(settings.path("pack.base")?),
            Err(_) => None,
        };
        let institution = common
            .institution
            .ok_or(ConfigFault::Missing("institution"))?;
        let cell = Cell {
            id: common.home.cell,
            institution: institution.to_string(),
            environment: common.home.env.write(),
        };
        let trust = trust(&common.keys, cell).ok_or(StartFault::Keys("the trusted keys"))?;
        let pack =
            pack(&own, base.as_deref(), &trust).ok_or(StartFault::Keys("the country pack"))?;
        let clock = Arc::new(SystemClock);
        let reader = Reader::empty(pack, Arc::new(NoMovements), clock, Arc::new(trust));
        let files = std::iter::once(own).chain(base);
        Ok(Self {
            files: files.flat_map(|file| [signature(&file), file]).collect(),
            address: settings.address("configuration.address")?,
            reader: Arc::new(reader),
        })
    }

    /// The same for a program that a test cell may run without `configuration`: nothing where the
    /// file names no server of it. Every other environment refuses that.
    ///
    /// # Errors
    /// As [`Standing::read`].
    pub fn given(settings: &Settings, common: &Common) -> Result<Option<Self>, StartFault> {
        let absent = KEYS.iter().all(|key| settings.text(key).is_err());
        if absent && common.home.env == Env::Test {
            return Ok(None);
        }
        Self::read(settings, common).map(Some)
    }

    /// The files that the program reads again after its start, for its sandbox.
    #[must_use]
    pub fn files(&self) -> &[PathBuf] {
        &self.files
    }

    /// The port that the program connects to.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.address.port()
    }

    /// Whether the held snapshot is known to be the newest (`CFG-012`).
    #[must_use]
    pub fn current(&self) -> bool {
        self.reader.ready()
    }

    /// The release in force.
    #[must_use]
    pub fn release(&self) -> Release {
        Release::of(&self.reader)
    }

    /// Waits for the first snapshot (`CFG-112`), then follows the newer ones beside the program.
    /// While it is not known to be the newest, the program is not ready, changes nothing and
    /// does no work of its own (`CFG-012`).
    ///
    /// # Errors
    /// Without a certificate that can be read.
    pub async fn begin(
        &self,
        common: &mut Common,
        module: Module,
        alerts: &Alerts,
    ) -> Result<(), StartFault> {
        let source = common.source()?;
        let follower = Follower::new(common.home, module, source, self.address)
            .ok_or(StartFault::Serve("no part serves the configuration"))?;
        while !self.reader.ready() {
            if !follower.follow(&self.reader).await {
                tokio::time::sleep(EAGER).await;
            }
        }
        let current = self.reader.clone();
        common.while_current(Arc::new(move || current.ready()));
        let (reader, alerts) = (self.reader.clone(), alerts.clone());
        common.beside(async move {
            loop {
                if !follower.follow(&reader).await {
                    if !reader.ready() {
                        alerts.raise("config.stale");
                    }
                    tokio::time::sleep(POLL_INTERVAL).await;
                }
            }
        });
        Ok(())
    }
}

/// One snapshot on one day, with the pack that counts.
#[derive(Clone)]
pub struct Release {
    reader: Arc<Reader>,
    snapshot: Arc<Snapshot>,
    day: String,
}

impl Release {
    /// What this reader holds now. Whether it is the newest, [`Reader::ready`] says.
    #[must_use]
    pub fn of(reader: &Arc<Reader>) -> Self {
        let now = SystemClock.now();
        let date = |text: String| text.chars().take(10).collect::<String>();
        // The day of the institution decides, not that of the world (`CFG-003`).
        let zone = reader
            .pack()
            .on("calendar.timeZone", &date(now.to_string()));
        let zone = zone.and_then(|zone| match &zone.value {
            Setting::Code(name) => BusinessZone::of_pack(name).ok(),
            _ => None,
        });
        let day = zone.map_or_else(
            || date(now.to_string()),
            |zone| zone.local(now).0.to_string(),
        );
        Self {
            reader: reader.clone(),
            snapshot: reader.snapshot(),
            day,
        }
    }

    /// Its number and its day: what it says changes with either.
    pub(crate) fn mark(&self) -> (i64, &str) {
        (self.snapshot.number, &self.day)
    }

    /// Every document in force.
    #[must_use]
    pub fn all(&self) -> &Documents {
        &self.snapshot.documents
    }

    /// The documents of a kind, with their names.
    pub fn documents<'a>(
        &'a self,
        kind: &'a str,
    ) -> impl Iterator<Item = (&'a str, &'a serde_json::Value)> {
        let all = self.snapshot.documents.iter();
        all.filter(move |((of, _), _)| of == kind)
            .map(|((_, name), document)| (name.as_str(), document))
    }

    /// The days without business; nothing if the pack or a document names none that exists.
    pub(crate) fn rest(&self) -> Option<Rest> {
        let of_pack = |key| self.law(key);
        Rest::with(
            of_pack("calendar.weekend"),
            of_pack("holidays.list"),
            &self.snapshot.documents,
        )
    }

    /// The country of the pack.
    #[must_use]
    pub fn country(&self) -> &str {
        &self.reader.pack().country
    }

    /// What the institution has chosen for a setting of a module, in the words of the register.
    pub(crate) fn setting(&self, key: &str) -> Option<String> {
        match self.law(key)? {
            Setting::Code(text) => Some(text),
            Setting::Number(number) => Some(number.to_string()),
            Setting::Flag(flag) => Some(if flag { "on" } else { "off" }.to_owned()),
            Setting::List(all) => Some(all.into_iter().collect::<Vec<_>>().join(", ")),
            Setting::Table(_) => None,
        }
    }

    /// The value of a key from the pack and the institution.
    pub(crate) fn law(&self, key: &str) -> Option<Setting> {
        let (pack, documents) = (self.reader.pack(), &self.snapshot.documents);
        checks::effective(key, None, &self.day, pack, documents).map(|found| found.value)
    }

    /// Whether the country says that it has no rule for this key.
    pub(crate) fn unlimited(&self, key: &str) -> bool {
        self.reader.pack().unlimited(key)
    }
}

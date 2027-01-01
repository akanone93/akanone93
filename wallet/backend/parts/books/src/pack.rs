// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Keeps the resolution pack of a proof in a folder that the archive outside the cell takes
//! over, closed for the persons whom the institution has named (`WAL-093`, `WAL-094`).

use std::fs::{self, File};
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kit_db::Context;
use kit_document::{Closed, Folder, Readers};
use kit_ids::{BusinessDate, Random};
use kit_money::Currency;
use kit_program::config::{ConfigFault, Settings};
use wallets::{Fault, PackFile, PackLists, PackSink, Wallets};

/// The settings of the pack: where it is kept, the certificates of the persons, and the lists
/// that the institution keeps itself.
pub const PACK_KEYS: [&str; 3] = ["pack.folder", "pack.persons", "pack.lists"];

/// More than this is no certificate and no list of an institution.
const LARGEST: u64 = 16 << 20;
/// A pack that is not finished. The archive takes no folder with such a name.
const UNFINISHED: &str = ".unfinished-";

/// Where packs are made.
pub struct Packs {
    folder: PathBuf,
    persons: PathBuf,
    lists: PathBuf,
    random: Arc<dyn Random>,
}

/// A folder in which every file is on the disk before it counts.
struct Shelf(PathBuf);

impl Folder for Shelf {
    fn put(&mut self, name: &str, content: &[u8]) -> bool {
        let write = || {
            let mut file = File::create_new(self.0.join(name))?;
            file.write_all(content)?;
            file.sync_all()
        };
        write().is_ok()
    }
}

struct Sink(Closed<Shelf>);

impl PackSink for Sink {
    fn line(&mut self, file: PackFile, line: &str) -> Result<(), Fault> {
        self.0.line(file.name(), line).map_err(|_| refused())
    }
}

const fn refused() -> Fault {
    Fault::Damaged("pack folder")
}

fn small(path: &Path) -> Option<Vec<u8>> {
    let size = fs::metadata(path).ok()?.len();
    (size <= LARGEST).then(|| fs::read(path).ok())?
}

/// The folder itself, so that what was put into it or renamed in it survives a crash.
fn settled(folder: &Path) -> Result<(), Fault> {
    let synced = File::open(folder).and_then(|folder| folder.sync_all());
    synced.map_err(|_| refused())
}

fn gone(folder: &Path) -> Result<(), Fault> {
    match fs::remove_dir_all(folder) {
        Err(fault) if fault.kind() != ErrorKind::NotFound => Err(refused()),
        _ => Ok(()),
    }
}

impl Packs {
    /// Reads [`PACK_KEYS`] and tries whether the persons and the lists are complete, so that it
    /// shows at the start and not on the day the institution fails.
    ///
    /// # Errors
    /// The first setting that is missing, or whose content cannot be used.
    pub fn read(settings: &Settings, random: Arc<dyn Random>) -> Result<Self, ConfigFault> {
        let packs = Self {
            folder: settings.path("pack.folder")?,
            persons: settings.path("pack.persons")?,
            lists: settings.path("pack.lists")?,
            random,
        };
        let wrong = |key, why| move || ConfigFault::Invalid(key, why);
        let persons = "certificates of 2 to 20 persons with keys for RSA of 3,072 bits or more";
        let persons = wrong("pack.persons", persons);
        packs.readers().ok_or_else(persons)?;
        let lists = "contracts, agents, suppliers and persons, each with its line of names";
        packs.given().ok_or_else(wrong("pack.lists", lists))?;
        Ok(packs)
    }

    /// The certificates, one file for each person, as DER.
    fn readers(&self) -> Option<Readers> {
        let mut all = Vec::new();
        for entry in fs::read_dir(&self.persons).ok()? {
            all.push(small(&entry.ok()?.path())?);
        }
        Readers::new(all).ok()
    }

    /// The four lists, each a file with rows of texts as JSON.
    fn given(&self) -> Option<PackLists> {
        let list = |name: &str| {
            let rows: Vec<Vec<String>> =
                serde_json::from_slice(&small(&self.lists.join(name))?).ok()?;
            let width = rows.first().map(Vec::len).filter(|width| *width > 0)?;
            rows.iter().all(|row| row.len() == width).then_some(rows)
        };
        Some(PackLists {
            contracts: list("contracts.json")?,
            agents: list("agents.json")?,
            suppliers: list("suppliers.json")?,
            persons: list("persons.json")?,
        })
    }

    /// Makes the pack of the latest proof of this day and answers its folder, named after day,
    /// currency and version of the proof. Done again it changes nothing. After a crash it begins
    /// anew, and a folder with its final name is always whole.
    ///
    /// # Errors
    /// Those of [`Wallets::write_pack`], and `Damaged` if a file cannot be kept.
    pub async fn make(
        &self,
        wallets: &Wallets,
        context: &mut Context,
        currency: Currency,
        day: BusinessDate,
    ) -> Result<PathBuf, Fault> {
        let name = format!("{day}-{}", currency.code());
        let write = async |sink: &mut Sink, lists: &PackLists| {
            let proof = wallets.write_pack(context, currency, day, lists, sink);
            Ok(proof.await?.version)
        };
        self.keep(&name, write).await
    }

    async fn keep(
        &self,
        name: &str,
        write: impl AsyncFnOnce(&mut Sink, &PackLists) -> Result<u32, Fault>,
    ) -> Result<PathBuf, Fault> {
        let making = self.folder.join(format!("{UNFINISHED}{name}"));
        gone(&making)?;
        let made = self.write(&making, write).await;
        let version = match made {
            Ok(version) => version,
            Err(fault) => {
                gone(&making)?;
                return Err(fault);
            }
        };
        let last = self.folder.join(format!("{name}-{version}"));
        if last.is_dir() {
            gone(&making)?;
        } else {
            settled(&making)?;
            fs::rename(&making, &last).map_err(|_| refused())?;
        }
        settled(&self.folder)?;
        Ok(last)
    }

    async fn write(
        &self,
        making: &Path,
        write: impl AsyncFnOnce(&mut Sink, &PackLists) -> Result<u32, Fault>,
    ) -> Result<u32, Fault> {
        let readers = self.readers().ok_or_else(refused)?;
        let lists = self.given().ok_or_else(refused)?;
        fs::create_dir(making).map_err(|_| refused())?;
        let mut sink = Sink(Closed::new(
            readers,
            Shelf(making.to_path_buf()),
            self.random.clone(),
        ));
        let version = write(&mut sink, &lists).await?;
        sink.0.finish().map_err(|_| refused())?;
        Ok(version)
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::disallowed_types,
        reason = "a test fails loudly, and a program that knows nothing of this system opens the files"
    )]

    use std::collections::BTreeMap;
    use std::process::Command;

    use kit_ids::SystemRandom;

    use super::*;

    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> Self {
            let at = std::env::temp_dir().join(format!("packs-{name}-{}", std::process::id()));
            for folder in ["out", "persons", "lists"] {
                fs::create_dir_all(at.join(folder)).unwrap();
            }
            let home = Self(at);
            for list in ["contracts", "agents", "suppliers", "persons"] {
                home.list(list, r#"[["name"],["one"]]"#);
            }
            home.person("a");
            home.person("b");
            home
        }

        fn list(&self, name: &str, rows: &str) {
            fs::write(self.0.join(format!("lists/{name}.json")), rows).unwrap();
        }

        fn openssl(&self, words: &str) -> Vec<u8> {
            let mut command = Command::new("openssl");
            let out = command.args(words.split(' ')).current_dir(&self.0);
            let out = out.output().unwrap();
            assert!(out.status.success(), "{words}");
            out.stdout
        }

        fn person(&self, name: &str) {
            self.openssl(&format!(
                "req -x509 -newkey rsa:3072 -nodes -subj /CN={name} -days 2 -outform DER \
                 -keyout {name}.key -out persons/{name}.crt"
            ));
        }

        fn packs(&self) -> Result<Packs, ConfigFault> {
            let all = BTreeMap::from([
                ("pack.folder", self.0.join("out")),
                ("pack.persons", self.0.join("persons")),
                ("pack.lists", self.0.join("lists")),
            ]);
            let text: String = all
                .iter()
                .flat_map(|(key, path)| [key, " = ", path.to_str().unwrap(), "\n"])
                .collect();
            Packs::read(
                &Settings::read(&text, [], &PACK_KEYS).unwrap(),
                Arc::new(SystemRandom),
            )
        }

        fn out(&self) -> Vec<String> {
            let all = fs::read_dir(self.0.join("out")).unwrap();
            let name = |entry: fs::DirEntry| entry.file_name().into_string().unwrap();
            let mut all: Vec<String> = all.map(|entry| name(entry.unwrap())).collect();
            all.sort();
            all
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    async fn two(sink: &mut Sink, lists: &PackLists) -> Result<u32, Fault> {
        sink.line(PackFile::Claims, "\"a\"\r\n")?;
        sink.line(
            PackFile::Agents,
            &format!("{}\r\n", lists.agents.concat().join(",")),
        )?;
        std::future::ready(Ok(3)).await
    }

    // Verifies: WAL-093, WAL-094.
    #[tokio::test]
    async fn a_pack_with_its_final_name_is_whole_and_a_named_person_reads_it() {
        let home = Home::new("whole");
        let packs = home.packs().unwrap();
        // What a crash has left is no pack and does not stand in the way.
        let left = home.0.join("out/.unfinished-2026-03-10-ETB");
        fs::create_dir(&left).unwrap();
        fs::write(left.join("claims.csv.0001.p7m"), "half").unwrap();
        let made = packs.keep("2026-03-10-ETB", two).await.unwrap();
        assert_eq!(home.out(), ["2026-03-10-ETB-3"]);
        let read = |part: &str| {
            let file = made.join(part);
            let file = file.to_str().unwrap();
            home.openssl(&format!(
                "cms -decrypt -binary -inform DER -in {file} -inkey b.key -recip persons/b.crt"
            ))
        };
        assert_eq!(read("claims.csv.0001.p7m"), b"\"a\"\r\n");
        assert_eq!(read("agents.csv.0001.p7m"), b"name,one\r\n");
        let before = fs::read(made.join("contents.csv.p7m")).unwrap();
        // Again: the pack that stands is not touched.
        packs.keep("2026-03-10-ETB", two).await.unwrap();
        assert_eq!(home.out(), ["2026-03-10-ETB-3"]);
        assert_eq!(fs::read(made.join("contents.csv.p7m")).unwrap(), before);
    }

    // Verifies: WAL-093.
    #[tokio::test]
    async fn a_pack_that_fails_leaves_nothing() {
        let home = Home::new("fails");
        let packs = home.packs().unwrap();
        let fails = async |sink: &mut Sink, lists: &PackLists| {
            two(sink, lists).await?;
            Err(Fault::Damaged("sum"))
        };
        assert!(packs.keep("2026-03-10-ETB", fails).await.is_err());
        assert_eq!(home.out().len(), 0);
        // A person who was taken away later: nothing is closed for one alone.
        fs::remove_file(home.0.join("persons/b.crt")).unwrap();
        assert!(packs.keep("2026-03-10-ETB", two).await.is_err());
        assert_eq!(home.out().len(), 0);
    }

    #[test]
    fn a_program_without_persons_or_lists_does_not_start() {
        let home = Home::new("start");
        assert!(home.packs().is_ok());
        for wrong in ["[]", "[[]]", r#"[["a"],["b","c"]]"#, "no list"] {
            home.list("suppliers", wrong);
            assert!(home.packs().is_err(), "{wrong}");
        }
        home.list("suppliers", r#"[["name"]]"#);
        assert!(home.packs().is_ok(), "an empty list has its line of names");
        fs::write(home.0.join("persons/c.crt"), "nothing").unwrap();
        assert!(home.packs().is_err());
    }
}

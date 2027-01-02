// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The object store of this program (W-0039): the settings `files.*`, and the residency table
//! before each write (`SCR-162`). Without the settings the ports refuse.

use std::path::Path;

use kit_contract::Module;
use kit_files::{Access, Area, Fault, Files, Limits, Reference, S3, SealingKeys, Transport};
use kit_ids::{CalendarDate, SystemRandom};
use kit_program::config::{ConfigFault, Settings};
use kit_program::run::StartFault;
use kit_request::Home;
use standing::{Residency, Use};
use std::sync::Arc;
use zeroize::Zeroizing;

const ADDRESS: &str = "files.address";
const BUCKET: &str = "files.bucket";
const REGION: &str = "files.region";
const CA: &str = "files.ca";
const ACCESS: &str = "files.accessKey";
const SEALING: &str = "files.sealingKeys";
/// Where the store lies, as the residency table names places: the place registered for the
/// receiver.
const PLACE: &str = "files.place";

/// The settings of the store, all or none.
pub(crate) const KEYS: [&str; 7] = [ADDRESS, BUCKET, REGION, CA, ACCESS, SEALING, PLACE];

/// The pictures of documents that `onboarding` stores.
const DOCUMENT: Area = Area {
    module: "onboarding",
    kind: "document",
};

/// Their class (security §6.1).
const DOCUMENT_CLASS: &str = "sensitive";

/// A picture has at most 8 `MiB`; the module's own seal adds a little.
const MOST_DOCUMENT: usize = 8 * 1_048_576 + 64;

/// The store of one module.
pub(crate) struct Stored {
    files: Files,
    place: String,
    /// What the program must be able to connect to.
    pub(crate) port: u16,
}

fn text_of(settings: &Settings, name: &'static str) -> Result<Zeroizing<String>, StartFault> {
    let path = settings.path(name)?;
    let text = std::fs::read_to_string(Path::new(&path));
    let text = text.map_err(|_| ConfigFault::Invalid(name, "a file that can be read"))?;
    Ok(Zeroizing::new(text))
}

/// The store that the file names; nothing where it names none.
///
/// # Errors
/// Half of the settings, a file that cannot be read or has not its form, and a module that
/// stores nothing.
pub(crate) fn read(
    settings: &Settings,
    module: Module,
    home: Home,
) -> Result<Option<Stored>, StartFault> {
    if KEYS.iter().all(|key| settings.text(key).is_err()) {
        return Ok(None);
    }
    if module != Module::Onboarding {
        return Err(ConfigFault::Invalid(ADDRESS, "only for the module onboarding").into());
    }
    let address = settings.address(ADDRESS)?;
    let bucket = settings.text(BUCKET)?.to_owned();
    let region = settings.text(REGION)?.to_owned();
    let place = settings.text(PLACE)?.to_owned();
    let authority = text_of(settings, CA)?;
    let access = Access::parse(&text_of(settings, ACCESS)?)
        .map_err(|_| ConfigFault::Invalid(ACCESS, "the ID and the secret, one line each"))?;
    let keys = SealingKeys::parse(&text_of(settings, SEALING)?)
        .map_err(|_| ConfigFault::Invalid(SEALING, "lines `<ID> <64 hex>`"))?;
    let s3 = S3 {
        address,
        bucket,
        region,
        access,
        transport: Transport::Tls(authority.as_bytes().to_vec()),
    };
    let limits = Limits::default();
    let store = s3.store(limits);
    let store = store.map_err(|_| ConfigFault::Invalid(CA, "certificates in PEM form"))?;
    // Cell, environment and part of the program.
    let cell = home.identity(home.part);
    Ok(Some(Stored {
        files: Files::new(store, cell, keys, Arc::new(SystemRandom), limits),
        place,
        port: address.port(),
    }))
}

impl Stored {
    /// Stores a picture, if the table permits it at the place of the store.
    pub(crate) async fn keep(
        &self,
        table: &Residency,
        today: CalendarDate,
        sealed: &[u8],
        raise: impl Fn(&'static str) + Send,
    ) -> Option<String> {
        if !table.allows(DOCUMENT_CLASS, Use::Store, &self.place, today) {
            raise("files.residencyRefused");
            return None;
        }
        let stored = self.files.put(DOCUMENT, &[], sealed).await;
        stored.ok().map(|reference| reference.as_str().to_owned())
    }

    /// The picture of this reference.
    pub(crate) async fn fetch(
        &self,
        reference: &str,
        raise: impl Fn(&'static str) + Send,
    ) -> Option<Vec<u8>> {
        let Some(reference) = Reference::parse(reference) else {
            raise("files.unreadable");
            return None;
        };
        let found = self
            .files
            .get(DOCUMENT, &reference, &[], MOST_DOCUMENT)
            .await;
        if found == Err(Fault::NotFound) {
            raise("files.unreadable");
        }
        found.ok()
    }

    /// Deletes it; done as well when it was gone already.
    pub(crate) async fn remove(&self, reference: &str) -> Option<()> {
        let reference = Reference::parse(reference)?;
        self.files.delete(DOCUMENT, &reference).await.ok()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test may stop at a broken answer")]

    use std::sync::Mutex;

    use kit_ids::CellId;
    use kit_request::Part;
    use object_store::memory::InMemory;
    use proofs::Env;
    use serde_json::json;

    use super::*;

    fn stored(place: &str) -> Stored {
        let keys = SealingKeys::parse(&format!("1 {}", "0a".repeat(32))).unwrap();
        let store = Arc::new(InMemory::new());
        let random = Arc::new(SystemRandom);
        Stored {
            files: Files::new(store, "cell", keys, random, Limits::default()),
            place: place.to_owned(),
            port: 443,
        }
    }

    // Verifies: SCR-162.
    #[tokio::test]
    async fn a_picture_is_stored_only_where_the_table_permits_and_read_until_it_is_deleted() {
        let table = Residency::of_document(&json!({"table": [{"class": "sensitive",
            "use": "store", "place": "XT", "basis": "Law", "evidence": "L1"}]}))
        .unwrap();
        let today = CalendarDate::parse("2027-01-02").unwrap();
        let raised = Mutex::new(Vec::new());
        let raise = |alert: &'static str| raised.lock().unwrap().push(alert);

        let abroad = stored("XQ");
        assert_eq!(abroad.keep(&table, today, b"picture", raise).await, None);
        let none = stored("XT")
            .keep(&Residency::default(), today, b"picture", raise)
            .await;
        assert_eq!(none, None);
        assert_eq!(*raised.lock().unwrap(), ["files.residencyRefused"; 2]);
        raised.lock().unwrap().clear();

        let home = stored("XT");
        let reference = home.keep(&table, today, b"picture", raise).await.unwrap();
        let read = home.fetch(&reference, raise).await;
        assert_eq!(read.as_deref(), Some(&b"picture"[..]));
        assert_eq!(home.remove(&reference).await, Some(()));
        assert_eq!(home.remove(&reference).await, Some(()));
        assert_eq!(home.remove("../other").await, None);
        assert_eq!(home.fetch(&reference, raise).await, None);
        assert_eq!(home.fetch("../other", raise).await, None);
        assert_eq!(*raised.lock().unwrap(), ["files.unreadable"; 2]);
    }

    #[test]
    fn half_of_the_settings_does_not_start_and_none_is_no_store() {
        let settings = |text: &str| Settings::read(text, Vec::new(), &KEYS).unwrap();
        let home = Home {
            cell: CellId::parse("cel_01jv000000e00800000000000a").unwrap(),
            env: Env::Test,
            part: Part::home(Module::Onboarding).unwrap(),
        };
        let read = |text: &str, module| read(&settings(text), module, home);
        assert!(read("", Module::Onboarding).unwrap().is_none());
        assert!(read("", Module::Payments).unwrap().is_none());
        for key in KEYS {
            let half = format!("{key} = /a\n");
            assert!(read(&half, Module::Onboarding).is_err(), "{key}");
            assert!(read(&half, Module::Payments).is_err(), "{key}");
        }
    }
}

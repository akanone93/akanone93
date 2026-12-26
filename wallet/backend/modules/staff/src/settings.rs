// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings of staff.md §9. The document sets the widest limit; a version with two
//! signatures narrows it. A version that does not fit counts for nothing, as a whole.

use core::time::Duration;
use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;

use kit_db::Tx;
use proofs::{Hash, StaffContent, StaffKind, Word as _};

use crate::fault::Fault;
use crate::module::Core;
use crate::queries::{AddSetting, KeyByCredential, LatestSetting, MayRelease};
use crate::webauthn::{decode, signed};
use crate::{Outside, SettingsVersion, StaffError, Trust};

/// The operations of the row "Every person signed in" of §10.
const OWN_WORK: [&str; 9] = [
    "staff.RenewToken",
    "staff.EndSession",
    "staff.ListSessions",
    "staff.ListChanges",
    "staff.GetChange",
    "staff.SignChange",
    "staff.ObjectChange",
    "staff.WithdrawChange",
    "staff.ListEmergencies",
];

/// Each number with its bounds; times in seconds, the waiting time in hours.
const NUMBERS: [(&str, u32, u32); 14] = [
    // Set for the installation; the keys of the tokens of staff follow it too.
    ("identity.keyOverlap", 86_400, 2_592_000),
    ("staff.sessionLife", 3600, 43_200),
    ("staff.idleLife", 300, 1800),
    ("staff.displayLife", 3600, 86_400),
    ("staff.sessionsMax", 1, 5),
    ("staff.refusalsMax", 3, 20),
    ("staff.listAge", 60, 3600),
    ("staff.changeLife", 3600, 604_800),
    ("staff.assignmentLife", 1, 12),
    ("staff.unusedLife", 30, 180),
    ("staff.loosenWait", 24, 168),
    ("staff.moneyStep", 0, 10),
    ("staff.personsStep", 1, 5000),
    ("staff.emergencyLife", 900, 14_400),
];

/// The settings that the built operations use.
#[derive(Clone, Debug)]
pub(crate) struct Settings {
    pub(crate) session_life: u32,
    pub(crate) idle_life: u32,
    pub(crate) sessions_max: u32,
    pub(crate) refusals_max: u32,
    pub(crate) list_age: u32,
    pub(crate) key_overlap: u32,
    pub(crate) change_life: u32,
    pub(crate) assignment_life: u32,
    pub(crate) unused_life: u32,
    pub(crate) loosen_wait: u32,
    pub(crate) emergency_life: u32,
    pub(crate) computers_required: bool,
    pub(crate) models: Vec<String>,
    pub(crate) open: Vec<String>,
    pub(crate) directory: bool,
    pub(crate) networks_narrowed: bool,
}

/// The settings in force and whether they are too old to act on.
#[derive(Clone, Debug)]
pub(crate) struct Rules {
    pub(crate) set: Settings,
    pub(crate) stale: bool,
}

impl Rules {
    /// Refuses everything but reading, own sign-out and stopping while the settings are old.
    pub(crate) fn fresh(&self) -> Result<(), Fault> {
        if self.stale {
            return Err(StaffError::ListsTooOld.into());
        }
        Ok(())
    }

    pub(crate) fn open(&self, operation: &str) -> Result<(), Fault> {
        if !self.set.open.iter().any(|name| name == operation) {
            return Err(StaffError::StaffRightMissing.into());
        }
        Ok(())
    }

    /// What no request can show yet is refused where the institution asks for it.
    pub(crate) fn surroundings(&self) -> Result<(), StaffError> {
        if self.set.computers_required {
            return Err(StaffError::ComputerNotKnown);
        }
        if self.set.networks_narrowed {
            return Err(StaffError::StaffNotSignedIn);
        }
        Ok(())
    }
}

fn list(value: &str) -> Vec<String> {
    let entries = value.split(',').filter(|entry| !entry.is_empty());
    entries.map(str::to_owned).collect()
}

fn network(entry: &str) -> bool {
    let Some((address, bits)) = entry.split_once('/') else {
        return false;
    };
    let longest = match address.parse::<IpAddr>() {
        Ok(IpAddr::V4(_)) => 32,
        Ok(IpAddr::V6(_)) => 128,
        Err(_) => return false,
    };
    bits.parse::<u8>().is_ok_and(|bits| bits <= longest)
}

/// Reads all values of a version; nothing if one is unknown or wider than the document.
pub(crate) fn read(values: &BTreeMap<&str, &str>, trust: &Trust) -> Option<Settings> {
    let mut set = Settings {
        session_life: 36_000,
        idle_life: 900,
        sessions_max: 2,
        refusals_max: 5,
        list_age: 600,
        key_overlap: 604_800,
        change_life: 259_200,
        assignment_life: 12,
        unused_life: 90,
        loosen_wait: 24,
        emergency_life: 7200,
        computers_required: true,
        models: trust.models.clone(),
        open: OWN_WORK.map(str::to_owned).to_vec(),
        directory: true,
        networks_narrowed: false,
    };
    for (&key, &value) in values {
        take(&mut set, (key, value), trust)?;
    }
    Some(set)
}

fn take(set: &mut Settings, (key, value): (&str, &str), trust: &Trust) -> Option<()> {
    if let Some((_, low, high)) = NUMBERS.iter().find(|(name, ..)| *name == key) {
        let number = value.parse::<u32>().ok()?;
        if !(low..=high).contains(&&number) {
            return None;
        }
        match key {
            "staff.sessionLife" => set.session_life = number,
            "staff.idleLife" => set.idle_life = number,
            "staff.sessionsMax" => set.sessions_max = number,
            "staff.refusalsMax" => set.refusals_max = number,
            "staff.listAge" => set.list_age = number,
            "identity.keyOverlap" => set.key_overlap = number,
            "staff.changeLife" => set.change_life = number,
            "staff.assignmentLife" => set.assignment_life = number,
            "staff.unusedLife" => set.unused_life = number,
            "staff.loosenWait" => set.loosen_wait = number,
            "staff.emergencyLife" => set.emergency_life = number,
            _ => {}
        }
        return Some(());
    }
    match (key, value) {
        ("staff.managedComputers", "required" | "optional") => {
            set.computers_required = value == "required";
        }
        ("staff.directorySource", "on" | "off") => set.directory = value == "on",
        ("staff.keyModels", _) => {
            set.models = list(value);
            let known = set.models.iter().all(|m| trust.models.contains(m));
            known.then_some(())?;
        }
        ("staff.openOwnWork", _) => {
            set.open = list(value);
            let part = set
                .open
                .iter()
                .all(|name| OWN_WORK.contains(&name.as_str()));
            let kept = set.open.iter().any(|name| name == "staff.EndSession");
            (part && kept).then_some(())?;
        }
        ("staff.networks", _) => {
            let ranges = list(value);
            (ranges.len() <= 64 && ranges.iter().all(|r| network(r))).then_some(())?;
            set.networks_narrowed = !ranges.is_empty();
        }
        _ => return None,
    }
    Some(())
}

/// The one text of the values of a version, whose digest is signed.
fn body(values: &[(String, String)]) -> Option<String> {
    let mut sorted = BTreeMap::new();
    for (key, value) in values {
        let plain = |text: &str| !text.contains(['\n', '=']);
        if !plain(key) || !plain(value) || sorted.insert(key, value).is_some() {
            return None;
        }
    }
    let lines = sorted.iter().map(|(key, value)| format!("{key}={value}\n"));
    Some(lines.collect())
}

fn values(body: &str) -> BTreeMap<&str, &str> {
    body.lines()
        .filter_map(|line| line.split_once('='))
        .collect()
}

/// The content of the version, if it is the content of exactly these values.
fn content(version: &SettingsVersion, text: &str) -> Option<StaffContent> {
    let content = StaffContent::read(&version.content).ok()?;
    let fits = content.kind == StaffKind::Config
        && content.op.as_str() == "staff.settings"
        && content.reference.as_str() == format!("staff.settings:{}", version.number)
        && content.digest == Hash::of(text.as_bytes());
    fits.then_some(content)
}

impl<O: Outside> Core<O> {
    /// The settings in force. A newer version is taken only when two different persons who hold
    /// the right to release it have signed exactly its values with their keys.
    pub(crate) async fn rules(&self, tx: &mut Tx<'_>) -> Result<Rules, Fault> {
        let stored = tx.optional::<LatestSetting>(()).await?;
        let (mut number, text) = stored.unwrap_or_default();
        let mut set = read(&values(&text), &self.trust).ok_or(Fault::Damaged)?;
        let loaded = self.outside.settings();
        let newer = loaded.as_ref().and_then(|l| l.version.as_ref());
        let newer = newer.filter(|v| i64::try_from(v.number).is_ok_and(|n| n > number));
        if let Some(version) = newer
            && let Some((text, taken)) = self.accepted(tx, version).await?
        {
            number = i64::try_from(version.number).map_err(|_| Fault::Damaged)?;
            tx.run::<AddSetting>((number, &text)).await?;
            set = taken;
        }
        let age = Duration::from_secs(u64::from(set.list_age));
        let stale = loaded.is_none_or(|l| {
            let old = self
                .clock
                .now()
                .unix_millis()
                .saturating_sub(l.read_at.unix_millis());
            // A reading dated ahead of the clock is no better than an old one.
            !u128::try_from(old).is_ok_and(|old| old <= age.as_millis())
        });
        Ok(Rules { set, stale })
    }

    async fn accepted(
        &self,
        tx: &mut Tx<'_>,
        version: &SettingsVersion,
    ) -> Result<Option<(String, Settings)>, Fault> {
        let Some(text) = body(&version.values) else {
            return Ok(None);
        };
        let Some(set) = read(&values(&text), &self.trust) else {
            return Ok(None);
        };
        let Some(content) = content(version, &text) else {
            return Ok(None);
        };
        let now = u64::try_from(self.clock.now().unix_millis()).map_err(|_| Fault::Damaged)?;
        if now < content.not_before.as_millis() || now >= content.expires.as_millis() {
            return Ok(None);
        }
        let Some(stopped) = self.outside.stopped() else {
            return Ok(None);
        };
        let [_, _] = version.signatures.as_slice() else {
            return Ok(None);
        };
        let mut persons = BTreeSet::new();
        for signature in &version.signatures {
            let nonce = decode(&signature.nonce).and_then(|n| <[u8; 32]>::try_from(n).ok());
            let challenge =
                nonce.and_then(|nonce| content.challenge(&nonce).ok().map(|hash| hash.write()));
            let (Some(credential), Some(challenge)) = (decode(&signature.credential_id), challenge)
            else {
                return Ok(None);
            };
            // Two signatures, so two reads; never more.
            let Some((_, person, public, model, thumbprint)) =
                tx.optional::<KeyByCredential>((&credential,)).await?
            else {
                return Ok(None);
            };
            // The release's list, not the narrowed one: a narrowing must stay one that can
            // be taken back.
            let barred = !self.trust.models.contains(&model)
                || stopped.iter().any(|key| key.as_slice() == thumbprint);
            if barred || !signed(signature, &challenge, &public, &self.trust) {
                return Ok(None);
            }
            persons.insert(person);
        }
        let persons: Vec<_> = persons.into_iter().collect();
        // Read without a lock: the request locks its persons later, all in one statement.
        // Only those who hold the right for it now can release a setting (STF-020).
        let may = tx.optional::<MayRelease>((&persons,)).await?;
        let taken = may.is_some_and(|(may,)| may);
        Ok(taken.then_some((text, set)))
    }
}

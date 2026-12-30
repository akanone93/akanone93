// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Features for a person, the brand and the minimum app version (CFG-070 to 076, 080). Served
//! from the snapshot in memory. What is not known about a person keeps a feature off.

use std::collections::BTreeSet;

use kit_contract::{Admitted, Token};
use kit_errors::GeneralError;
use serde_json::Value;

use crate::checks::Documents;
use crate::module::{Configuration, Stop, code, damaged};
use crate::reader::Reader;
use crate::{ConfigDocument, ConfigError, base64, features, op};

/// The version of the interface that capabilities speak.
const INTERFACE: &str = "v1";

/// What is known of the person who asks. Unknown facts keep a restricted feature off.
#[derive(Clone, Copy, Debug, Default)]
pub struct Person<'a> {
    /// The role, such as `customer`.
    pub role: Option<&'a str>,
    /// The level of the customer.
    pub level: Option<&'a str>,
    /// The segment.
    pub segment: Option<&'a str>,
    /// The party, for a share of customers.
    pub party: Option<&'a str>,
}

/// Whether the audience and the dates of a feature let this person in on a day.
fn admits(name: &str, feature: &Value, person: Person<'_>, day: &str) -> bool {
    let within = |member: &str, fact: Option<&str>| {
        let list = feature.get(member).and_then(Value::as_array);
        list.is_none_or(|all| fact.is_some_and(|f| all.iter().any(|v| v.as_str() == Some(f))))
    };
    let text = |member: &str| feature.get(member).and_then(Value::as_str);
    let share = feature.get("share").and_then(Value::as_u64);
    let chosen = share.is_none_or(|share| {
        share >= 100
            || person.party.is_some_and(|party| {
                u64::from(features::bucket(name, party)) < share.saturating_mul(100)
            })
    });
    within("roles", person.role)
        && within("levels", person.level)
        && within("segments", person.segment)
        && text("starts").is_none_or(|from| from <= day)
        && text("ends").is_none_or(|to| day <= to)
        && chosen
}

fn declared(documents: &Documents) -> impl Iterator<Item = (&String, &Value)> {
    documents
        .iter()
        .filter(|((kind, _), _)| kind == "features")
        .filter_map(|(_, d)| d.get("features")?.as_object())
        .flatten()
}

impl Reader {
    /// Whether a feature is on for this person: the signed documents switch it and all it needs
    /// on, the pack allows it, no emergency switch holds one of them off, and the audience and
    /// dates of each let the person in. An owner module refuses with `WLT-0013` from it.
    #[must_use]
    pub fn feature(&self, name: &str, person: Person<'_>, day: &str) -> bool {
        let snapshot = self.snapshot();
        let documents = &snapshot.documents;
        if !features::on(name, documents, self.pack(), day) {
            return false;
        }
        // Everything it needs is on in the documents; the switch and the audience count too.
        let mut needed = BTreeSet::from([name]);
        let mut open = vec![name];
        while let Some(next) = open.pop() {
            let Some((_, found)) = declared(documents).find(|(f, _)| *f == next) else {
                return false;
            };
            if self.switched_off(next) || !admits(next, found, person, day) {
                return false;
            }
            let needs = found.get("requires").and_then(Value::as_array);
            for need in needs.into_iter().flatten().filter_map(Value::as_str) {
                if needed.insert(need) {
                    open.push(need);
                }
            }
        }
        true
    }

    /// The minimum app version of the institution.
    #[must_use]
    pub fn min_app_version(&self) -> Option<String> {
        let snapshot = self.snapshot();
        let institution = snapshot
            .documents
            .iter()
            .find(|((k, _), _)| k == "institution");
        let version =
            institution.and_then(|(_, d)| d.get("values")?.get("config.minAppVersion")?.as_str());
        version.map(str::to_owned)
    }

    /// Refuses a change from an app that is too old or does not say what it is (CFG-076).
    ///
    /// # Errors
    /// `WLT-1565`.
    pub fn require_app(&self, version: Option<&str>) -> Result<(), ConfigError> {
        let Some(minimum) = self.min_app_version() else {
            return Ok(());
        };
        if version.is_some_and(|v| at_least(v, &minimum)) {
            Ok(())
        } else {
            Err(ConfigError::AppUpdateRequired)
        }
    }
}

/// Whether a version of dotted numbers is not below the minimum; false for any other form.
fn at_least(version: &str, minimum: &str) -> bool {
    let read = |text: &str| {
        let parts: Option<Vec<u32>> = text.split('.').map(|p| p.parse().ok()).collect();
        parts.map(|mut p| {
            p.resize(4.max(p.len()), 0);
            p
        })
    };
    matches!((read(version), read(minimum)), (Some(v), Some(m)) if v >= m)
}

fn tag(of: &str) -> Result<Token, Stop> {
    let hash = crate::sign::hash_hex(of.as_bytes());
    let short: String = hash.chars().take(32).collect();
    Token::parse(&format!("e{short}")).map_err(damaged)
}

impl Configuration {
    pub(crate) fn capabilities(
        &self,
        admitted: &Admitted<op::GetCapabilities>,
        request: &crate::GetCapabilitiesRequest,
    ) -> Result<crate::GetCapabilitiesResponse, Stop> {
        let principal = admitted.principal();
        let session = principal.evidence().session();
        let party = session.map(|s| s.party().to_string());
        // A person learns only of himself; a module may ask for a party.
        let asked = request.party_id.map(|p| p.to_string());
        if principal.caller().is_person() && asked.is_some() && asked != party {
            return Err(GeneralError::NotFound.into());
        }
        let party = party.or(asked);
        let person = Person {
            role: party.as_ref().map(|_| principal.caller().word()),
            party: party.as_deref(),
            ..Person::default()
        };
        let day = self.today();
        let snapshot = self.reader.snapshot();
        let names: BTreeSet<&String> = declared(&snapshot.documents).map(|(n, _)| n).collect();
        let features = names
            .into_iter()
            .filter(|name| self.reader.feature(name, person, &day))
            .map(|name| code(name))
            .collect::<Result<Vec<_>, _>>()?;
        let notices = self.reader.notices(self.clock.now());
        let minimum = self.reader.min_app_version();
        let version = request.app_version.as_ref().map(kit_contract::Code::as_str);
        let update_required = self.reader.require_app(version).is_err();
        let listed: Vec<&str> = features.iter().map(kit_contract::Code::as_str).collect();
        let noted: Vec<String> = notices
            .iter()
            .map(|n| format!("{} {:?}", n.id.as_str(), n.state))
            .collect();
        let entity_tag = tag(&format!(
            "{INTERFACE} {listed:?} {noted:?} {minimum:?} {update_required}"
        ))?;
        let unchanged = request.entity_tag.as_ref() == Some(&entity_tag);
        Ok(crate::GetCapabilitiesResponse {
            unchanged,
            entity_tag,
            interface_version: (!unchanged).then(|| code(INTERFACE)).transpose()?,
            features: if unchanged { Vec::new() } else { features },
            notices: if unchanged { Vec::new() } else { notices },
            min_app_version: minimum
                .filter(|_| !unchanged)
                .map(|m| code(&m))
                .transpose()?,
            update_required,
        })
    }

    pub(crate) fn brand_of(
        &self,
        request: &crate::GetBrandRequest,
    ) -> Result<crate::GetBrandResponse, Stop> {
        let snapshot = self.reader.snapshot();
        let found = snapshot.documents.iter().find(|((k, _), _)| k == "brand");
        let (key, value) = found.ok_or(GeneralError::NotFound)?;
        let stored = snapshot.versions.get(key).ok_or_else(|| damaged(()))?;
        let content = crate::json::canonical(value);
        let hash = crate::sign::hash_hex(content.as_bytes());
        let entity_tag = tag(&content)?;
        let unchanged = request.entity_tag.as_ref() == Some(&entity_tag);
        let document = ConfigDocument {
            version_id: crate::module::id(stored.id)?,
            kind: code(&key.0)?,
            name: code(&key.1)?,
            number: u64::try_from(stored.number).map_err(damaged)?,
            schema_version: crate::schema::SCHEMA_VERSION,
            content: base64::encode(content.as_bytes())?,
            content_hash: kit_contract::Hash::parse(&hash).map_err(damaged)?,
        };
        Ok(crate::GetBrandResponse {
            unchanged,
            entity_tag,
            brand: (!unchanged).then_some(document),
        })
    }
}

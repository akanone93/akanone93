// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The places that the institution serves (`CFG-064`): countries, and regions of a country.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::Release;

/// The places of the release in force; without a list none is served.
#[derive(Clone, Debug, Default)]
pub struct Served(BTreeSet<String>);

impl Served {
    /// The places that the institution lists.
    #[must_use]
    pub fn of(release: &Release) -> Self {
        Self::read(release.documents("institution").map(|(_, one)| one))
    }

    fn read<'a>(institution: impl Iterator<Item = &'a Value>) -> Self {
        let lists = institution.filter_map(|one| one.get("places")?.as_array());
        let places = lists.flatten().filter_map(Value::as_str);
        Self(places.map(str::to_owned).collect())
    }

    /// Whether a person, outlet or company of this country is served. Where only regions of it
    /// are listed, the region has to be named and to be one of them.
    #[must_use]
    pub fn holds(&self, country: &str, region: Option<&str>) -> bool {
        let of_country = |region: &str| {
            let code = format!("{country}-{region}");
            let whole = region.starts_with(&format!("{country}-"));
            self.0.contains(&code) || whole && self.0.contains(region)
        };
        self.0.contains(country) || region.is_some_and(of_country)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::Served;

    // Verifies: CFG-064 (U).
    #[test]
    fn only_a_listed_country_or_a_named_region_of_it_is_served() {
        let listed = json!({"places": ["XU", "XV-N"]});
        let served = Served::read([&listed].into_iter());
        assert!(served.holds("XU", None) && served.holds("XU", Some("any")));
        assert!(served.holds("XV", Some("N")) && served.holds("XV", Some("XV-N")));
        for (country, region) in [
            ("XV", None),
            ("XV", Some("S")),
            ("XV", Some("XU")),
            ("XT", Some("XV-N")),
            ("XT", None),
            ("", None),
            ("X", Some("U")),
        ] {
            assert!(!served.holds(country, region), "{country} {region:?}");
        }
        for nothing in [json!({}), json!({"places": []}), json!({"places": "XU"})] {
            let served = Served::read([&nothing].into_iter());
            assert!(!served.holds("XU", None), "{nothing}");
        }
    }
}

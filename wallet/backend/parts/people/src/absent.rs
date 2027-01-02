// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The ports of `consent` whose other side is not joined yet: every answer is "not known",
//! which the module refuses.

use std::sync::{Arc, PoisonError};

use consent::{
    Answer, ConsentPurpose, Outside, Person, Ports, Processing, Settings, StepRule, Text,
};
use kit_ids::{Clock as _, Instant, PartyId, SystemClock};
use standing::Live;

use crate::ages::Found;
use crate::chosen::Known;

/// Every other part; only the release and the persons of the work in hand are known.
#[derive(Clone)]
pub(crate) struct Absent {
    known: Arc<Live<Known>>,
    pub(crate) found: Found,
}

impl Ports for Absent {
    fn settings(&self) -> Settings {
        self.known.now().settings
    }
    fn current_text(&self, purpose: ConsentPurpose, language: &str) -> Option<Text> {
        self.known.now().text(purpose, language, SystemClock.now())
    }
    fn person(&self, party: PartyId) -> Option<Person> {
        let found = self.found.lock().unwrap_or_else(PoisonError::into_inner);
        found.get(&party).cloned()
    }
    fn agent_proof(&self, _: PartyId, _: &str, _: &str, _: &str) -> bool {
        false
    }
    fn incident_steps(&self, class: &str) -> Option<Vec<StepRule>> {
        self.known.now().steps(class)
    }
    fn business_due(&self, found: Instant, days: u32) -> Option<Instant> {
        self.known.now().ends(found, days)
    }
    fn data_locations(&self) -> Vec<String> {
        self.known.now().locations(SystemClock.now())
    }
    fn permits(&self) -> Vec<(String, Instant)> {
        self.known.now().permits()
    }
    fn processors(&self) -> Vec<Processing> {
        Vec::new()
    }
    fn open_matters(&self, _: PartyId) -> Option<bool> {
        None
    }
    fn cases_concern(&self, _: PartyId, _: &[String]) -> Option<bool> {
        None
    }
    fn relationship_closed(&self, _: PartyId) -> Option<bool> {
        None
    }
    fn identity_checked(&self, _: PartyId) -> bool {
        false
    }
    fn correction_evidenced(&self, _: PartyId, _: &str) -> bool {
        false
    }
    fn holders(&self) -> Vec<String> {
        consent::holders_of_data()
    }
}

impl Absent {
    pub(crate) fn to(known: Arc<Live<Known>>) -> Self {
        let found = Found::default();
        Self { known, found }
    }

    /// The same, with a place of its own for the persons of one call.
    pub(crate) fn for_one_call(&self) -> Self {
        Self::to(self.known.clone())
    }

    /// The versions that customers have to know now.
    pub(crate) fn accepted(&self) -> Vec<consent::ConsentTermsRequirement> {
        self.known.now().accepted(SystemClock.now())
    }

    /// The rules of the release on how long data is kept.
    pub(crate) fn kept(&self) -> Option<Vec<consent::RetentionRule>> {
        self.known.now().retention.clone()
    }
}

impl Outside for Absent {
    fn tell_receiver<'a>(&'a self, _: &'a str, _: &'a str) -> Answer<'a, bool> {
        Box::pin(async { false })
    }
    fn build_copy<'a>(&'a self, _: &'a str, _: &'a [String]) -> Answer<'a, Option<String>> {
        Box::pin(async { None })
    }
    fn find_affected<'a>(
        &'a self,
        _: &'a [String],
        _: &'a str,
    ) -> Answer<'a, Option<Vec<PartyId>>> {
        Box::pin(async { None })
    }
    fn delete_file<'a>(&'a self, _: &'a str) -> Answer<'a, bool> {
        Box::pin(async { false })
    }
}

#[cfg(test)]
mod tests {
    // Verifies: CNS-045, CNS-046.
    #[test]
    fn a_copy_asks_every_module_that_the_register_names_once() {
        let holders = consent::holders_of_data();
        let mut once = holders.clone();
        once.dedup();
        assert_eq!(holders, once);
        for module in ["messages", "parties", "cards"] {
            assert!(holders.iter().any(|h| h == module), "{module}: {holders:?}");
        }
    }
}

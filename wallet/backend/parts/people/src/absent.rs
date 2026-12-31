// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The ports of `consent` whose other side is not joined yet: every answer is "not known",
//! which the module refuses.

use std::sync::Arc;

use consent::{
    Answer, ConsentPurpose, Outside, Person, Ports, Processing, Settings, StepRule, Text,
};
use kit_ids::{Clock as _, Instant, PartyId, SystemClock};
use standing::Live;

use crate::chosen::Known;

/// Every other part; only the release is known.
#[derive(Clone)]
pub(crate) struct Absent(pub(crate) Arc<Live<Known>>);

impl Ports for Absent {
    fn settings(&self) -> Settings {
        self.0.now().settings
    }
    fn current_text(&self, purpose: ConsentPurpose, language: &str) -> Option<Text> {
        self.0.now().text(purpose, language, SystemClock.now())
    }
    fn person(&self, _: PartyId) -> Option<Person> {
        None
    }
    fn agent_proof(&self, _: PartyId, _: &str, _: &str, _: &str) -> bool {
        false
    }
    fn incident_steps(&self, class: &str) -> Option<Vec<StepRule>> {
        self.0.now().steps(class)
    }
    fn business_due(&self, found: Instant, days: u32) -> Option<Instant> {
        self.0.now().ends(found, days)
    }
    fn data_locations(&self) -> Vec<String> {
        self.0.now().locations()
    }
    fn permits(&self) -> Vec<(String, Instant)> {
        Vec::new()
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
        Vec::new()
    }
}

impl Absent {
    /// The versions that customers have to know now.
    pub(crate) fn accepted(&self) -> Vec<consent::ConsentTermsRequirement> {
        self.0.now().accepted(SystemClock.now())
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

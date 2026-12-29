// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The ports of `consent` whose other side is not joined yet: every answer is "not known",
//! which the module refuses.

use consent::{
    Answer, ConsentPurpose, Outside, Person, Ports, Processing, Settings, StepRule, Text,
};
use kit_ids::{Instant, PartyId};

pub(crate) struct Absent;

impl Ports for Absent {
    fn settings(&self) -> Settings {
        Settings::default()
    }
    fn current_text(&self, _: ConsentPurpose, _: &str) -> Option<Text> {
        None
    }
    fn person(&self, _: PartyId) -> Option<Person> {
        None
    }
    fn agent_proof(&self, _: PartyId, _: &str, _: &str, _: &str) -> bool {
        false
    }
    fn incident_steps(&self, _: &str) -> Option<Vec<StepRule>> {
        None
    }
    fn business_due(&self, _: Instant, _: u32) -> Option<Instant> {
        None
    }
    fn data_locations(&self) -> Vec<String> {
        Vec::new()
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

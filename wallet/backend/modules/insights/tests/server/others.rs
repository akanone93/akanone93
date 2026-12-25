// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The other parts, as a test lets them answer.

use std::sync::{Mutex, MutexGuard, PoisonError};

use insights::{Answer, Consented, Entry, EntryPage, Others, Unavailable};
use kit_ids::{ConsentId, Instant, PartyId};

pub(crate) const RECORD: &str = "cns_01jv000000e00800000000000a";
pub(crate) const NEXT_RECORD: &str = "cns_01jv000000e00800000000000g";

#[derive(Default)]
pub(crate) struct Said {
    /// Nothing: the service is silent.
    pub(crate) consent: Option<Consented>,
    /// Answers that come before `consent`, one for each call.
    pub(crate) consent_first: Vec<Option<Consented>>,
    pub(crate) minor: Option<bool>,
    /// The history in the order in which it is delivered.
    pub(crate) history: Vec<Entry>,
    pub(crate) alerts: Vec<PartyId>,
}

pub(crate) struct StandIn(Mutex<Said>);

pub(crate) fn yes(record: &str) -> Consented {
    Consented::Yes {
        record: ConsentId::parse(record).unwrap(),
        by_guardian: false,
    }
}

impl StandIn {
    pub(crate) fn new() -> Self {
        Self(Mutex::new(Said {
            consent: Some(yes(RECORD)),
            minor: Some(false),
            ..Said::default()
        }))
    }

    pub(crate) fn said(&self) -> MutexGuard<'_, Said> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn ready<'a, T: Send + 'a>(answer: Option<T>) -> Answer<'a, T> {
    Box::pin(core::future::ready(answer.ok_or(Unavailable)))
}

impl Others for StandIn {
    fn consent(&self, _: PartyId) -> Answer<'_, Consented> {
        let mut said = self.said();
        if said.consent_first.is_empty() {
            ready(said.consent)
        } else {
            ready(said.consent_first.remove(0))
        }
    }

    fn minor(&self, _: PartyId) -> Answer<'_, bool> {
        ready(self.said().minor)
    }

    fn entries<'a>(
        &'a self,
        _: PartyId,
        cursor: Option<&'a str>,
        limit: u32,
    ) -> Answer<'a, EntryPage> {
        let said = self.said();
        let from: usize = cursor.map_or(0, |cursor| cursor.parse().unwrap());
        let limit = usize::try_from(limit).unwrap();
        let entries: Vec<Entry> = said
            .history
            .iter()
            .skip(from)
            .take(limit)
            .cloned()
            .collect();
        let next = from + entries.len();
        ready(Some(EntryPage {
            more: next < said.history.len(),
            cursor: Some(next.to_string()),
            entries,
        }))
    }

    fn erasure_late(&self, party: PartyId, _: Instant) -> Answer<'_, ()> {
        self.said().alerts.push(party);
        ready(Some(()))
    }
}

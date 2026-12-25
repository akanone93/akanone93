// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `onboarding`, `wallets`, `parties` and `identity` are in these tests.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

use business::{Application, Denied, Others, Unavailable};
use kit_contract::Refused;
use kit_db::{Tx, Work};
use kit_errors::{Failure, GeneralError};
use kit_ids::{ApprovalId, PartyId, RelationId, WalletId};

/// What the others answer and what they were asked; a test changes it.
#[derive(Default)]
pub(crate) struct Said {
    pub(crate) applications: BTreeMap<String, Application>,
    /// `parties` refuses every right.
    pub(crate) refused: bool,
    /// Nobody answers.
    pub(crate) down: bool,
    pub(crate) relations: BTreeMap<(PartyId, PartyId), (RelationId, Vec<&'static str>)>,
    pub(crate) wallets: BTreeMap<String, WalletId>,
    pub(crate) ended: Vec<RelationId>,
    pub(crate) sessions_ended: Vec<PartyId>,
    pub(crate) asked_codes: Vec<&'static str>,
    /// The content for which `identity` has verified a PIN in a living USSD session; nothing
    /// means that nobody answers. `wrong_pin` refuses.
    pub(crate) pin_for: Option<String>,
    pub(crate) wrong_pin: bool,
    /// What `movement`, `guard` and `parties` know and were told.
    pub(crate) engine: crate::engine::Known,
}

#[derive(Default)]
pub(crate) struct StandIn(Mutex<Said>);

impl StandIn {
    pub(crate) fn said(&self) -> MutexGuard<'_, Said> {
        self.0.lock().unwrap()
    }

    fn answer<'a, T: Send + 'a>(
        &self,
        with: impl FnOnce(&mut Said) -> Option<T>,
    ) -> Work<'a, T, Unavailable> {
        let mut said = self.said();
        let done = if said.down { None } else { with(&mut said) };
        Box::pin(core::future::ready(done.ok_or(Unavailable)))
    }

    fn right<'a>(&self, code: &'static str) -> Work<'a, (), Denied> {
        let mut said = self.said();
        said.asked_codes.push(code);
        let done = if said.down {
            Err(Denied::Unavailable)
        } else if said.refused {
            let refused = Refused::from(Failure::from(GeneralError::NotAllowed));
            Err(Denied::Refused(Box::new(refused)))
        } else {
            Ok(())
        };
        Box::pin(core::future::ready(done))
    }
}

fn fresh(prefix: &str, count: usize) -> String {
    format!("{prefix}_01jv000000e00800000000{count:04}")
}

impl Others for StandIn {
    fn application<'a>(&'a self, application: &'a str) -> Work<'a, Application, Unavailable> {
        self.answer(|said| said.applications.get(application).cloned())
    }

    fn open_wallet<'a>(
        &'a self,
        _: PartyId,
        application: &'a str,
    ) -> Work<'a, WalletId, Unavailable> {
        self.answer(|said| {
            let next = fresh("wal", said.wallets.len() + 100);
            let wallet = *said
                .wallets
                .entry(application.to_owned())
                .or_insert_with(|| WalletId::parse(&next).unwrap());
            Some(wallet)
        })
    }

    fn add_relation<'a>(
        &'a self,
        person: PartyId,
        organisation: PartyId,
        codes: &'a [&'static str],
    ) -> Work<'a, RelationId, Unavailable> {
        self.answer(|said| {
            let next = fresh("rel", said.relations.len() + 100);
            let entry = said
                .relations
                .entry((person, organisation))
                .or_insert_with(|| (RelationId::parse(&next).unwrap(), codes.to_vec()));
            Some(entry.0)
        })
    }

    fn sync_relation<'a>(
        &'a self,
        relation: RelationId,
        codes: &'a [&'static str],
    ) -> Work<'a, (), Unavailable> {
        self.answer(|said| {
            let found = said.relations.values_mut().find(|r| r.0 == relation);
            if let Some(found) = found {
                found.1 = codes.to_vec();
            }
            Some(())
        })
    }

    fn end_relation(&self, relation: RelationId) -> Work<'_, (), Unavailable> {
        self.answer(|said| {
            said.ended.push(relation);
            said.relations.retain(|_, r| r.0 != relation);
            Some(())
        })
    }

    fn end_sessions(&self, person: PartyId, _: PartyId) -> Work<'_, (), Unavailable> {
        self.answer(|said| {
            said.sessions_ended.push(person);
            Some(())
        })
    }

    fn verifies<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        signature: &'a [u8],
    ) -> Work<'a, bool, Unavailable> {
        let holds = signature == b"signed";
        self.answer(|_| Some(holds))
    }

    fn ussd_proof<'a>(
        &'a self,
        _: PartyId,
        _: ApprovalId,
        content: &'a str,
    ) -> Work<'a, (), Denied> {
        let said = self.said();
        let done = if said.wrong_pin {
            let refused = Refused::from(Failure::from(GeneralError::ApprovalRequired));
            Err(Denied::Refused(Box::new(refused)))
        } else if said.pin_for.as_deref() == Some(content) {
            Ok(())
        } else {
            Err(Denied::Unavailable)
        };
        Box::pin(core::future::ready(done))
    }

    fn check_right(&self, _: PartyId, _: PartyId, code: &'static str) -> Work<'_, (), Denied> {
        self.right(code)
    }

    fn check_right_in<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: PartyId,
        _: PartyId,
        code: &'static str,
    ) -> Work<'t, (), Denied> {
        self.right(code)
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `parties`, `merchants`, `business`, `operations` and the platform are in these tests.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard};

use kit_contract::Hash;
use kit_contract::shared::queue::QueueItem;
use kit_db::{DbError, Tx, Work};
use kit_ids::{MiniAppId, PartyId, ShopId};
use marketplace::{
    Alert, Company, MarketAutomaticCheck, Organisation, Outside, Standing, Submitted, Unavailable,
};

pub(crate) const SHOP: &str = "sto_01jv000000e00800000000000a";

/// What the others answer; a test changes it.
pub(crate) struct Said {
    pub(crate) standing: Standing,
    pub(crate) shop: bool,
    pub(crate) age: Option<u32>,
    /// The checks that fail, and those that are not run.
    pub(crate) failed: Vec<MarketAutomaticCheck>,
    pub(crate) missing: Vec<MarketAutomaticCheck>,
    pub(crate) served: BTreeMap<(String, u32), String>,
    pub(crate) refused_rights: BTreeSet<&'static str>,
    pub(crate) queued: Vec<QueueItem>,
    pub(crate) alerts: Vec<Alert>,
}

pub(crate) struct Others(Mutex<Said>);

impl Others {
    pub(crate) fn new() -> Self {
        Self(Mutex::new(Said {
            standing: Standing::Active,
            shop: true,
            age: Some(30),
            failed: Vec::new(),
            missing: Vec::new(),
            served: BTreeMap::new(),
            refused_rights: BTreeSet::new(),
            queued: Vec::new(),
            alerts: Vec::new(),
        }))
    }

    pub(crate) fn said(&self) -> MutexGuard<'_, Said> {
        self.0.lock().unwrap()
    }

    pub(crate) fn alerts(&self) -> Vec<&'static str> {
        self.said().alerts.iter().map(|a| a.reason).collect()
    }
}

fn done<'a, T: Send + 'a, E: Send + 'a>(value: T) -> Work<'a, T, E> {
    Box::pin(core::future::ready(Ok(value)))
}

impl Outside for Others {
    fn organisation(&self, _: PartyId) -> Work<'_, Organisation, Unavailable> {
        let said = self.said();
        let shop = said.shop.then(|| ShopId::parse(SHOP).unwrap());
        done(Organisation {
            standing: said.standing,
            shop,
        })
    }

    fn age(&self, _: PartyId) -> Work<'_, Option<u32>, Unavailable> {
        done(self.said().age)
    }

    fn check<'a>(
        &'a self,
        _: &'a Submitted,
    ) -> Work<'a, Vec<(MarketAutomaticCheck, bool)>, Unavailable> {
        use MarketAutomaticCheck as C;
        let said = self.said();
        let all = [
            C::Signature,
            C::AddressList,
            C::ForbiddenCalls,
            C::Size,
            C::Performance,
            C::Accessibility,
        ];
        let run = all.into_iter().filter(|c| !said.missing.contains(c));
        done(run.map(|c| (c, !said.failed.contains(&c))).collect())
    }

    fn served(&self, mini_app: MiniAppId, version: u32) -> Work<'_, Option<Hash>, Unavailable> {
        let said = self.said();
        let served = said.served.get(&(mini_app.to_string(), version));
        done(served.map(|hash| Hash::parse(hash).unwrap()))
    }
}

impl Company for Others {
    fn holds<'a>(
        &'a self,
        _: PartyId,
        _: PartyId,
        right: &'static str,
    ) -> Work<'a, bool, Unavailable> {
        done(!self.said().refused_rights.contains(right))
    }

    fn queue<'t>(&'t self, _: &'t mut Tx<'_>, item: &'t QueueItem) -> Work<'t, (), DbError> {
        self.said().queued.push(item.clone());
        done(())
    }

    fn alert<'t>(&'t self, _: &'t mut Tx<'_>, alert: Alert) -> Work<'t, (), DbError> {
        self.said().alerts.push(alert);
        done(())
    }
}

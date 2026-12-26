// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `movement`, `guard` and `parties` are in these tests, for orders and suppliers.

use std::collections::BTreeMap;

use business::{
    BusinessRequirement, BusinessSignIn, Engine, Facts, OutsideAccount, Quoted, Taken, Unavailable,
};
use kit_contract::{EntityRef, KeptApproval};
use kit_db::Work;
use kit_ids::{PartyId, QuoteId, WalletId};
use kit_money::Money;

use crate::others::StandIn;

/// What they know and what they were told; a test changes it.
#[derive(Default)]
pub(crate) struct Known {
    pub(crate) facts: BTreeMap<String, Facts>,
    pub(crate) accounts: BTreeMap<String, OutsideAccount>,
    /// Nobody answers about contents and rules.
    pub(crate) silent: bool,
    /// The whole order or rule is refused.
    pub(crate) refuses: bool,
    pub(crate) released: Vec<(String, Vec<KeptApproval>)>,
    pub(crate) cancelled: Vec<String>,
    pub(crate) rules: Vec<String>,
    pub(crate) quoted: Vec<BusinessRequirement>,
    pub(crate) sign_ins: Vec<BusinessSignIn>,
    /// What other parts hold open.
    pub(crate) obligations: Vec<EntityRef>,
}

impl StandIn {
    fn engine<'a, T: Send + 'a>(
        &self,
        with: impl FnOnce(&mut Known) -> Option<T>,
    ) -> Work<'a, T, Unavailable> {
        let mut said = self.said();
        let down = said.down || said.engine.silent;
        let done = if down { None } else { with(&mut said.engine) };
        Box::pin(core::future::ready(done.ok_or(Unavailable)))
    }
}

fn taken(known: &Known) -> Taken {
    if known.refuses {
        Taken::Refused
    } else {
        Taken::Accepted
    }
}

impl Engine for StandIn {
    fn submit<'a>(
        &'a self,
        organisation: PartyId,
        software: PartyId,
        wallet: WalletId,
        target: &'a str,
        amount: Money,
        _key: &'a str,
    ) -> Work<'a, String, Unavailable> {
        let content = "mov_01jv000000e00800000000000z".to_owned();
        let facts = Facts {
            organisation,
            creator: software,
            wallet,
            amount,
            movement_type: "payment_send".to_owned(),
            content_hash: "0".repeat(64),
            target: target.to_owned(),
            deadline: None,
        };
        self.said().engine.facts.insert(content.clone(), facts);
        self.engine(|_| Some(content))
    }

    fn quote<'a>(
        &'a self,
        _: PartyId,
        _: PartyId,
        _: WalletId,
        _: &'a str,
        _: Money,
        required: &'a BusinessRequirement,
    ) -> Work<'a, Quoted, Unavailable> {
        self.engine(|known| {
            known.quoted.push(required.clone());
            Some(Quoted {
                quote: QuoteId::parse("qte_01jv000000e00800000000000a").unwrap(),
                movement_type: "p2p".to_owned(),
                fee: None,
            })
        })
    }

    fn facts<'a>(&'a self, content: &'a str) -> Work<'a, Facts, Unavailable> {
        self.engine(|known| known.facts.get(content).cloned())
    }

    fn release<'a>(
        &'a self,
        _: PartyId,
        content: &'a str,
        approvals: &'a [KeptApproval],
    ) -> Work<'a, Taken, Unavailable> {
        self.engine(|known| {
            known
                .released
                .push((content.to_owned(), approvals.to_vec()));
            Some(taken(known))
        })
    }

    fn cancel<'a>(&'a self, _: PartyId, content: &'a str) -> Work<'a, (), Unavailable> {
        self.engine(|known| {
            known.cancelled.push(content.to_owned());
            Some(())
        })
    }

    fn register_rule<'a>(
        &'a self,
        _: &'a str,
        change: &'a str,
        _: &'a str,
        _: &'a [KeptApproval],
    ) -> Work<'a, Taken, Unavailable> {
        self.engine(|known| {
            known.rules.push(change.to_owned());
            Some(taken(known))
        })
    }

    fn sign_ins(&self, _: PartyId, _: PartyId) -> Work<'_, Vec<BusinessSignIn>, Unavailable> {
        self.engine(|known| Some(known.sign_ins.clone()))
    }

    fn obligations<'a>(
        &'a self,
        _: PartyId,
        _: &'a [String],
    ) -> Work<'a, Vec<EntityRef>, Unavailable> {
        self.engine(|known| Some(known.obligations.clone()))
    }

    fn outside_account<'a>(
        &'a self,
        _: PartyId,
        external: &'a str,
    ) -> Work<'a, Option<OutsideAccount>, Unavailable> {
        self.engine(|known| Some(known.accounts.get(external).cloned()))
    }
}

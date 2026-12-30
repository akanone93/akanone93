// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! For whom a person asks, and whether the person may (TRF-004). The names that open an
//! operation come from the tables of rights of `business` and `merchants`, which the
//! declaration carries; `party.CheckRight` is asked at every call, so that a right that was
//! taken away ends at once.

use core::future::Future;

use kit_contract::{Admitted, Caller, Declared, Effect, Refused};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;
use kit_money::Money;

use crate::TransferSource;
use crate::fault::{Fault, not_found};
use crate::module::{TransferModule, customer};
use crate::ports::{Answered, Outside};

/// What a person wants to do for a company, a shop or a child.
pub struct Wish<'a> {
    /// The person who is signed in.
    pub person: &'a str,
    /// The party for which the person acts.
    pub whom: &'a str,
    /// The right of the relation that `party.CheckRight` is asked for: `view`, `operate` or
    /// `manage`.
    pub relation: &'static str,
    /// The names of the tables of rights that the session holds, one of which is enough;
    /// empty for a guardian.
    pub rights: Vec<&'static str>,
    /// The wallet of the payment, where the request names one.
    pub wallet: Option<&'a str>,
    /// The amount, where the request names one.
    pub amount: Option<Money>,
}

/// `party.CheckRight`, and for a company also the accounts and ceilings that `business` holds
/// for its user (`BUS-002`). Company software gets no here: it reaches only its own operations.
pub trait Acting: Send + Sync {
    /// Whether the person may. The refusal is passed on unchanged.
    fn may_act(
        &self,
        wish: &Wish<'_>,
    ) -> impl Future<Output = Answered<Result<(), Refused>>> + Send;
}

/// What a request touches: a wallet and an amount, where it names them.
#[derive(Clone, Copy, Default)]
pub(crate) struct Touches<'a> {
    pub(crate) wallet: Option<&'a str>,
    pub(crate) amount: Option<Money>,
}

/// The wallet that a source names; a linked account is none.
pub(crate) fn wallet_of(source: Option<&TransferSource>) -> Option<String> {
    match source {
        Some(TransferSource::WalletId(id)) => Some(id.to_string()),
        _ => None,
    }
}

fn relation<O: Declared>(rights: &[&'static str]) -> &'static str {
    let ends = |end: &str| rights.iter().any(|right| right.ends_with(end));
    if matches!(O::OPERATION.effect, Effect::Reads) {
        "view"
    } else if ends(".create") || ends(".sell") || rights.is_empty() {
        "operate"
    } else {
        "manage"
    }
}

impl<O: Outside> TransferModule<O> {
    /// The party whose payees, requests, schedules, splits and recalls the call is about: the
    /// person, or the company, shop or child for which the person may act.
    pub(crate) async fn party_of<Op: Declared>(
        &self,
        admitted: &Admitted<Op>,
        touches: Touches<'_>,
    ) -> Result<String, Fault> {
        let principal = admitted.principal();
        let Some(acting) = principal.acting_for() else {
            return customer(admitted);
        };
        let caller = principal.caller();
        let rights = admitted.held();
        let company = matches!(caller, Caller::Business | Caller::Merchant);
        if caller != Caller::Customer && !company || company && rights.is_empty() {
            return Err(not_found());
        }
        let session = admitted.evidence().session();
        let session = session.ok_or(Fault::General(GeneralError::NotAuthenticated))?;
        let person = session.party();
        // Money and payees belong to a party; a shop that is none owns nothing here.
        let whom = PartyId::parse(acting.whom().as_str()).map_err(|_| not_found())?;
        if whom == person {
            return Err(not_found());
        }
        let (person, whom) = (person.to_string(), whom.to_string());
        self.boundaries.step_boundary(Boundary::new(
            "transfer.Access",
            "check_right",
            Moment::BeforeSending,
        ));
        let wish = Wish {
            person: &person,
            whom: &whom,
            relation: relation::<Op>(&rights),
            rights,
            wallet: touches.wallet,
            amount: touches.amount,
        };
        self.outside.may_act(&wish).await?.map_err(Fault::Passed)?;
        Ok(whom)
    }
}

/// A standing order of a company is an order of `business` with the approvers of its rules
/// (BUS-023), and no approval of a guardian names a child yet: refused after the right.
pub(crate) fn own_only<O: Declared>(admitted: &Admitted<O>) -> Result<(), Fault> {
    match admitted.principal().acting_for() {
        None => Ok(()),
        Some(_) => Err(crate::fault::unbuilt()),
    }
}

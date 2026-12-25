// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! For whom a person asks, and whether the person may (LND-017, LND-018).

use kit_contract::{Caller, Channel, Principal};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::LendingModule;
use crate::fault::Fault;
use crate::ports::{Facts, Right};
use crate::product::{APP, Product, Terms};

/// A person, and the company or shop for which the person asks.
#[derive(Clone, Copy)]
pub(crate) struct Borrower {
    pub(crate) person: PartyId,
    pub(crate) acting_for: Option<PartyId>,
    caller: Caller,
}

/// What the person wants to do.
#[derive(Clone, Copy)]
pub(crate) enum Wish {
    /// Read products, applications and loans.
    Read,
    /// Prepare an application.
    Change,
}

impl Borrower {
    /// The borrower of a call of a person. A customer asks only for itself, a merchant or a
    /// person of a company only for somebody else.
    pub(crate) fn of(principal: &Principal) -> Result<Self, Fault> {
        let no = Fault::General(GeneralError::NotAllowed);
        let caller = principal.caller();
        let person = principal
            .party()
            .ok_or(Fault::General(GeneralError::NotAllowed))?;
        let acting_for = match principal.acting_for() {
            None if caller == Caller::Customer => None,
            Some(acting) if caller.acts_for_another() && caller != Caller::Partner => {
                let whom = PartyId::parse(acting.whom().as_str());
                Some(whom.map_err(|_| Fault::General(GeneralError::NotAllowed))?)
            }
            _ => return Err(no),
        };
        Ok(Self {
            person,
            acting_for,
            caller,
        })
    }

    /// Who owes: the company or shop where one is named.
    pub(crate) fn id(&self) -> PartyId {
        self.acting_for.unwrap_or(self.person)
    }

    fn right(&self, wish: Wish) -> &'static str {
        match (self.caller, wish) {
            (Caller::Merchant, _) => "shop.owner",
            (_, Wish::Read) => "company.loans.view",
            (_, Wish::Change) => "company.loans.create",
        }
    }
}

fn channel_word(channel: Channel) -> Option<&'static str> {
    match channel {
        Channel::App => Some(APP),
        Channel::Ussd => Some("ussd"),
        Channel::Business => Some("business"),
        Channel::Partner => Some("partner"),
        Channel::Ops | Channel::System => None,
    }
}

/// The channel of a request and, for the app, the store of the device.
pub(crate) struct Way {
    pub(crate) channel: &'static str,
    store: Option<String>,
}

impl Way {
    /// Whether this product is offered this way (LND-004).
    pub(crate) fn offers(&self, terms: &Terms, product: &Product) -> bool {
        product.channels.iter().any(|c| c == self.channel)
            && (self.channel != APP || product.allowed_in_store(terms, self.store.as_deref()))
    }
}

/// What keeps a party from borrowing, and the step that would remove it.
pub(crate) type Obstacle = (&'static str, &'static str);

fn of_person(facts: &Facts, product: &Product, terms: &Terms) -> Option<Obstacle> {
    let youngest = product.min_age.max(terms.majority_age);
    if !facts.active {
        Some(("active", "contact_support"))
    } else if facts.age.is_none_or(|age| age < youngest) {
        Some(("age", "wait_until_of_age"))
    } else {
        None
    }
}

fn of_borrower(facts: &Facts, product: &Product) -> Option<Obstacle> {
    let segment = |own: &String| product.segments.contains(own);
    if !facts.active {
        Some(("active", "contact_support"))
    } else if !product.levels.contains(&facts.level) {
        Some(("level", "raise_level"))
    } else if !facts.segments.iter().any(segment) {
        Some(("segment", "ask_institution"))
    } else {
        None
    }
}

impl LendingModule {
    /// Asks `parties` for the right of a person who acts for somebody else.
    pub(crate) async fn check_right(&self, who: Borrower, wish: Wish) -> Result<(), Fault> {
        let Some(whom) = who.acting_for else {
            return Ok(());
        };
        self.boundaries.step_boundary(Boundary::new(
            "lending.Access",
            "check_right",
            Moment::BeforeSending,
        ));
        let right = who.right(wish);
        match self
            .outside
            .parties
            .check_right(who.person, whom, right)
            .await
        {
            Right::Held => Ok(()),
            Right::Refused(error) => Err(Fault::Party(error)),
            Right::Unanswered => Err(Fault::down()),
        }
    }

    pub(crate) async fn terms(&self) -> Result<std::sync::Arc<Terms>, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "lending.Access",
            "terms",
            Moment::BeforeSending,
        ));
        self.outside.catalogue.terms().await.ok_or_else(Fault::down)
    }

    /// The way by which the request came.
    pub(crate) async fn way(&self, principal: &Principal) -> Result<Way, Fault> {
        let channel = channel_word(principal.channel());
        let channel = channel.ok_or(Fault::General(GeneralError::NotAllowed))?;
        let device = principal.device().filter(|_| channel == APP);
        let store = match device {
            Some(device) => {
                self.boundaries.step_boundary(Boundary::new(
                    "lending.Access",
                    "store",
                    Moment::BeforeSending,
                ));
                self.outside.stores.store(device.id).await
            }
            None => None,
        };
        Ok(Way { channel, store })
    }

    pub(crate) async fn facts(&self, party: PartyId) -> Result<Facts, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "lending.Access",
            "facts",
            Moment::BeforeSending,
        ));
        self.outside
            .parties
            .facts(party)
            .await
            .ok_or_else(Fault::down)
    }

    /// The first condition of LND-017 that does not hold: the person who asks has to be active
    /// and of age, the borrower active and of a level and segment of the product.
    pub(crate) async fn obstacle(
        &self,
        who: Borrower,
        product: &Product,
        terms: &Terms,
    ) -> Result<Option<Obstacle>, Fault> {
        let person = self.facts(who.person).await?;
        if let Some(found) = of_person(&person, product, terms) {
            return Ok(Some(found));
        }
        let borrower = match who.acting_for {
            Some(whom) => self.facts(whom).await?,
            None => person,
        };
        Ok(of_borrower(&borrower, product))
    }
}

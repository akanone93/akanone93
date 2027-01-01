// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Payments that an adult makes for another adult (PTY-123, PTY-125, PTY-127). The payer is the
//! owner of the wallet: prices, limits and messages are the owner's. The acting person signs in
//! and approves with the own phone, the content names the owner (`for`), and the movement names
//! both. What the relation allows is asked before every quote and again before the payment; the
//! sum of the month is counted in the database, in the transaction that stores the movement.

use core::future::Future;
use core::pin::Pin;
use std::sync::Arc;

use kit_contract::{Admitted, Declared, EntityRef};
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{Instant, PartyId, RelationId};
use kit_money::Money;

use crate::engine::{Asker, Engine, Fault, Receiver, row};
use crate::queries::{HelpedSum, PutQuoteHelper, TakeHelp};
use crate::{MovementEndpoint, MovementError, QuoteRequest};

/// The rights of `party.CheckRight` with which somebody may pay (parties.md §15.1).
const PAYS: [&str; 2] = ["help.pay", "help.pay_named"];
/// What an adult may pay for another adult. Nothing that gives the money a new form, takes it
/// out in cash or binds the owner for later, and no bill: whose account at a biller is paid,
/// nobody can tell.
const TYPES: [&str; 2] = ["p2p_transfer", "merchant_payment"];

/// What one adult may pay for another one now.
#[derive(Clone, Debug)]
pub struct Help {
    /// The relation that gives the right.
    pub relation: RelationId,
    /// Whether everybody may be paid, or only the payees that the owner has named.
    pub anybody: bool,
    /// The largest sum of a calendar month.
    pub most: Money,
    /// The payees that the owner has named: saved payees, merchants and parties.
    pub payees: Vec<EntityRef>,
    /// Everything in which the acting person holds a role, all of it.
    pub roles: Vec<EntityRef>,
}

/// An answer of another part.
pub type Helping<'a> = Pin<Box<dyn Future<Output = Option<Help>> + Send + 'a>>;

/// What `parties` says about an adult who acts for another one.
pub trait Helpers: Send + Sync {
    /// What `person` may pay for `owner` now, from current data; nothing without the right,
    /// without an answer, or if the roles of the person are not known to the last one.
    fn help(&self, person: PartyId, owner: PartyId) -> Helping<'_>;
}

/// The acting person of one call with what was answered for this call.
#[derive(Clone, Debug)]
pub(crate) struct Helper {
    pub(crate) person: PartyId,
    pub(crate) help: Help,
}

/// The owner for whom the caller acts as an adult for another adult; nothing for a person who
/// acts for nobody.
///
/// # Errors
/// `TypeNotAvailable` for everybody who acts for somebody in another way.
pub(crate) fn helped<O: Declared>(admitted: &Admitted<O>) -> Result<Option<PartyId>, Fault> {
    let Some(acting) = admitted.principal().acting_for() else {
        return Ok(None);
    };
    let owner = PartyId::parse(acting.whom().as_str()).ok();
    let owner = owner.filter(|_| PAYS.iter().any(|right| acting.holds(right)));
    owner
        .map(Some)
        .ok_or_else(|| MovementError::TypeNotAvailable.into())
}

impl Helper {
    /// Refuses a type, a currency or a payee that the relation does not open. The acting person
    /// and whatever that person holds a role in is paid only if the owner has named exactly it,
    /// also a payee whose holder nobody can tell.
    fn allows(&self, request: &QuoteRequest, payer: PartyId, to: &Receiver) -> Result<(), Fault> {
        let refused = || Fault::from(MovementError::NotForHelper);
        if !TYPES.contains(&request.movement_type.as_str())
            || request.amount.currency() != self.help.most.currency()
        {
            return Err(refused());
        }
        let owner = (to.owner != payer).then(|| to.owner.to_string());
        let mut all = named(&request.destination);
        all.extend(owner.clone());
        let holds = |list: &[EntityRef]| {
            let mut list = list.iter();
            list.any(|one| all.iter().any(|known| known == one.as_str()))
        };
        if holds(&self.help.payees) {
            return Ok(());
        }
        let own = owner.is_none_or(|owner| owner == self.person.to_string());
        if !self.help.anybody || own || holds(&self.help.roles) {
            return Err(refused());
        }
        Ok(())
    }
}

/// By what the endpoint can be named: the saved payee, the merchant or the wallet.
fn named(endpoint: &MovementEndpoint) -> Vec<String> {
    let reference = endpoint.reference.iter().map(ToString::to_string);
    let account = endpoint.account_id.iter().map(ToString::to_string);
    reference.chain(account).collect()
}

impl Engine {
    /// The same engine that lets adults pay for other adults.
    #[must_use]
    pub fn with_helpers(mut self, helpers: Arc<dyn Helpers>) -> Self {
        self.helpers = Some(helpers);
        self
    }

    /// Asks what the acting person may pay for the payer, outside every transaction.
    ///
    /// # Errors
    /// `NotAllowed` without the right or without an answer.
    pub(crate) async fn asked_help(&self, asker: &mut Asker) -> Result<(), Fault> {
        let Some(person) = asker.acting else {
            return Ok(());
        };
        let helpers = self.helpers.as_ref();
        let refused = || Fault::General(GeneralError::NotAllowed);
        let help = helpers.ok_or_else(refused)?.help(person, asker.party).await;
        let help = help.ok_or_else(refused)?;
        asker.helper = Some(Helper { person, help });
        Ok(())
    }

    /// The calendar month of the institution in which this instant lies.
    fn month(&self) -> Result<String, Fault> {
        let now = Instant::from_unix_millis(self.now()).map_err(|_| Fault::Damaged("instant"))?;
        let day = self.parts.zone.business_date(now, self.parts.closing);
        let day = day.map_err(|_| Fault::Damaged("date"))?.to_string();
        let month = day.rsplit_once('-').map(|(month, _)| month.to_owned());
        month.ok_or(Fault::Damaged("date"))
    }

    /// Refuses at the quote what the relation does not allow, or no longer in this month.
    pub(crate) async fn helper_allows(
        &self,
        tx: &mut Tx<'_>,
        asker: &Asker,
        request: &QuoteRequest,
        (to, pays): (&Receiver, Money),
    ) -> Result<(), Fault> {
        let Some(helper) = &asker.helper else {
            return Ok(());
        };
        helper.allows(request, asker.party, to)?;
        let (relation, month) = (row(helper.help.relation.to_bytes()), self.month()?);
        let taken = tx.optional::<HelpedSum>((relation, &month)).await?;
        let taken = taken
            .and_then(|(taken,)| taken.parse::<i64>().ok())
            .ok_or(Fault::Damaged("sum"))?;
        let after = taken.checked_add(pays.minor_units());
        if after.is_none_or(|after| after > helper.help.most.minor_units()) {
            return Err(MovementError::NotForHelper.into());
        }
        Ok(())
    }

    /// Notes under which relation a quote was made, and by whom.
    pub(crate) async fn keep_helper(
        tx: &mut Tx<'_>,
        asker: &Asker,
        quote: RowId,
    ) -> Result<(), Fault> {
        if let Some(helper) = &asker.helper {
            let relation = row(helper.help.relation.to_bytes());
            let person = helper.person.to_string();
            tx.optional::<PutQuoteHelper>((quote, relation, &person))
                .await?;
        }
        Ok(())
    }

    /// Counts the new movement in the month of the relation, under its lock.
    ///
    /// # Errors
    /// `NotForHelper` if the sum would be passed or the quote is one of another relation.
    pub(crate) async fn take_help(
        &self,
        tx: &mut Tx<'_>,
        asker: &Asker,
        movement: RowId,
    ) -> Result<(), Fault> {
        let Some(helper) = &asker.helper else {
            return Ok(());
        };
        let most = helper.help.most;
        let (person, month) = (helper.person.to_string(), self.month()?);
        let entry = (
            movement,
            row(helper.help.relation.to_bytes()),
            person.as_str(),
            month.as_str(),
            most.currency().code(),
            most.minor_units(),
        );
        match tx.optional::<TakeHelp>(entry).await? {
            Some((true,)) => Ok(()),
            Some((false,)) => Err(MovementError::NotForHelper.into()),
            None => Err(Fault::Damaged("answer")),
        }
    }
}

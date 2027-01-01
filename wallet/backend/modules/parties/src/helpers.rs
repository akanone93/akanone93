// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! An adult who acts for another adult (PTY-120 to PTY-127). The rights are a closed list of
//! their own, so a helper reaches nothing that was made for a guardian or a company; what may
//! be paid has a sum for the calendar month, and the relation always has an end.

use kit_contract::{Admitted, Approval, Caller, Declared, EntityRef, Principal};
use kit_db::Tx;
use kit_errors::GeneralError;
use kit_ids::{Instant, PartyId};
use kit_money::{Currency, Money};

use crate::relations::is_person;
use crate::{
    AddRelationRequest, Fault, Parties, PartyError, PartyHelp, PartyKind, PartyLevel,
    PartyRelationKind as Kind, PartyState,
};

/// See wallets, balances and entries of the owner.
const VIEW: &str = "help.view";
/// Pay whomever the owner could pay, within the sum.
const PAY: &str = "help.pay";
/// Pay only the payees that the owner has named, within the sum.
const PAY_NAMED: &str = "help.pay_named";
/// The most payees that an owner names.
const PAYEES: usize = 20;
const DAY: i64 = 86_400_000;

/// The terms of a helper as the database takes them: currency, minor units, payees.
pub(crate) type Kept = Option<Vec<String>>;

/// The approval that the kind needs beyond that of its operation (PTY-120, PTY-122).
pub(crate) fn approved<O: Declared>(admitted: &Admitted<O>, kind: Kind) -> Result<(), Fault> {
    if kind != Kind::HelperOf {
        return Ok(());
    }
    let needed: &[Approval] = match admitted.principal().caller() {
        Caller::Staff => &[Approval::FourEyes, Approval::Reason],
        Caller::Customer => &[Approval::ApprovePlus],
        _ => return Err(PartyError::CallerNotAllowed.into()),
    };
    admitted.demand(needed).map_err(Fault::General)
}

/// Whether the caller may end a relation of this kind: a helper is sent away with the session
/// alone (PTY-124), everything else needs an approval of a person.
pub(crate) fn may_end<O: Declared>(admitted: &Admitted<O>, kind: Kind) -> Result<(), Fault> {
    if kind == Kind::HelperOf || !is_person(admitted.principal()) {
        return Ok(());
    }
    admitted
        .demand(&[Approval::Approve])
        .map_err(Fault::General)
}

/// Whether the relation counts at once: staff enter it from a document of a court or a signed
/// one (PTY-122); otherwise the helper must accept.
pub(crate) fn by_document(caller: &Principal, request: &AddRelationRequest) -> bool {
    request.kind == Kind::HelperOf && caller.caller() == Caller::Staff
}

/// The terms of the relation, or why they do not hold together. Every kind but a helper has
/// none and none of the rights of one.
pub(crate) fn terms(request: &AddRelationRequest) -> Result<Kept, Fault> {
    let holds = |right: &str| request.rights.iter().any(|one| one.as_str() == right);
    if request.kind != Kind::HelperOf {
        let mut rights = request.rights.iter();
        return match (
            &request.help,
            rights.any(|one| one.as_str().starts_with("help.")),
        ) {
            (None, false) => Ok(None),
            (Some(_), _) => Err(Fault::field("help")),
            (None, true) => Err(Fault::field("rights")),
        };
    }
    let known = request
        .rights
        .iter()
        .all(|one| [VIEW, PAY, PAY_NAMED].contains(&one.as_str()));
    if !known || !holds(VIEW) || request.rights.len() > 3 {
        return Err(Fault::field("rights"));
    }
    let pays = holds(PAY) || holds(PAY_NAMED);
    let help = request.help.as_ref();
    let most = help.and_then(|help| help.most);
    let payees = help.map_or(&[][..], |help| &help.payees[..]);
    let named = !payees.is_empty();
    if pays != most.is_some_and(|most| most.minor_units() > 0) || (most.is_some() && !pays) {
        return Err(Fault::field("most"));
    }
    if payees.len() > PAYEES || (holds(PAY_NAMED) && !named) || (named && !pays) {
        return Err(Fault::field("payees"));
    }
    let mut kept = Vec::new();
    if let Some(most) = most {
        kept.push(most.currency().code().to_owned());
        kept.push(most.minor_units().to_string());
        kept.extend(payees.iter().map(|payee| payee.as_str().to_owned()));
    }
    Ok(Some(kept).filter(|kept| !kept.is_empty()))
}

/// The stored terms as the interface gives them.
pub(crate) fn read(
    kind: Kind,
    (currency, most, payees): (Option<String>, Option<i64>, &str),
) -> Result<Option<PartyHelp>, Fault> {
    if kind != Kind::HelperOf {
        return Ok(None);
    }
    let damaged = || Fault::Damaged("help");
    let most = match (currency, most) {
        (Some(currency), Some(units)) => {
            let currency = Currency::parse(&currency).map_err(|_| damaged())?;
            Some(Money::new(currency, units))
        }
        (None, None) => None,
        _ => return Err(damaged()),
    };
    let payees = payees.split_whitespace().map(EntityRef::parse);
    Ok(Some(PartyHelp {
        most,
        payees: payees.collect::<Result<_, _>>().map_err(|_| damaged())?,
    }))
}

impl Parties {
    /// Whether the institution offers it at all, and the end that it allows at most. The end
    /// of a document is that of the document.
    pub(crate) fn helper_until(&self, document: bool, until: Option<Instant>) -> Result<(), Fault> {
        let days = i64::from(self.settings.helper_max_days);
        if days == 0 {
            return Err(Fault::General(GeneralError::FeatureDisabled));
        }
        let until = until.ok_or(Fault::field("valid_to"))?;
        let left = until
            .unix_millis()
            .saturating_sub(self.clock.now().unix_millis());
        if !document && left > days.saturating_mul(DAY) {
            return Err(Fault::field("valid_to"));
        }
        Ok(())
    }

    /// Both are adults whose identity was checked, and active (PTY-120). Neither learns from
    /// the answer which of them is not.
    pub(crate) async fn both_proven(
        &self,
        tx: &mut Tx<'_>,
        both: [PartyId; 2],
    ) -> Result<(), Fault> {
        for party in both {
            let head = self.head(tx, party).await?;
            let proven = head.kind == PartyKind::Person
                && head.state == PartyState::Active
                && head.level != PartyLevel::Level0
                && head.exact_birth();
            if !proven || !self.of_age(tx, party).await? {
                return Err(PartyError::StateNotAllowed.into());
            }
        }
        Ok(())
    }
}

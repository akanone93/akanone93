// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Relations and rights (PTY-060 to PTY-065). Nobody gives himself a right: a person offers
//! a role towards itself to somebody else, and what needs acceptance only the other accepts.

use crate::reading::manages;
use kit_contract::{Admitted, Caller, EntityRef, Module, Principal};
use kit_db::{RowId, Tx};
use kit_ids::{CalendarDate, Instant, PartyId, RelationId};

use crate::helpers;
use crate::keys::KeyKind;
use crate::module::row;
use crate::queries::{
    AddRelationRow, Lapsed, MajorityEnd, MoveRelation, ReadRelation, SetGuardianEnd,
};
use crate::reading::code;
use crate::register::clear;
use crate::seal::{seal, unseal};
use crate::{
    AcceptRelationRequest, AcceptRelationResponse, AddRelationRequest, AddRelationResponse,
    EndRelationRequest, EndRelationResponse, Fault, Parties, PartyError, PartyEvent, PartyKind,
    PartyRelation, PartyRelationAdded, PartyRelationEnded, PartyRelationKind as Kind,
    PartyRelationState as State, op,
};

/// A stored relation as the queries return it.
pub(crate) type Stored = (
    RowId,
    String,
    String,
    String,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    bool,
    Option<String>,
    Option<i64>,
    String,
);

/// The kinds that begin only when the other party accepts.
const fn needs_acceptance(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::JointHolderOf
            | Kind::MemberOf
            | Kind::NomineeOf
            | Kind::TrustedPersonOf
            | Kind::HelperOf
    )
}

/// The modules that own a kind of relation.
const fn owners(kind: Kind) -> &'static [Module] {
    match kind {
        Kind::OwnerOf | Kind::DirectorOf => &[Module::Onboarding, Module::Business],
        Kind::OperatesOutlet => &[Module::Agents, Module::Merchants],
        Kind::AssistantOf | Kind::SuperAgentOf => &[Module::Agents],
        Kind::CashierOf => &[Module::Merchants],
        Kind::BusinessUserOf => &[Module::Business],
        Kind::GuardianOf => &[Module::Onboarding],
        Kind::JointHolderOf => &[Module::Wallets],
        Kind::MemberOf => &[Module::Savings, Module::Wallets],
        Kind::NomineeOf => &[Module::Wallets, Module::Onboarding],
        Kind::TrustedPersonOf => &[Module::Identity],
        // Only the owner, or staff with a document.
        Kind::HelperOf => &[],
    }
}

pub(crate) fn is_person(caller: &Principal) -> bool {
    matches!(
        caller.caller(),
        Caller::Customer | Caller::Agent | Caller::Business
    )
}

/// Whether the reference is the person or what it acts for.
pub(crate) fn is_own(caller: &Principal, reference: &str) -> bool {
    caller.party().is_some_and(|p| p.to_string() == reference)
        || caller
            .acting_for()
            .is_some_and(|a| a.whom().as_str() == reference)
}

fn owns(caller: &Principal, kind: Kind) -> bool {
    caller.caller() == Caller::Staff
        || caller
            .calling_module()
            .is_some_and(|m| owners(kind).contains(&m))
}

/// Who may offer this relation.
fn may_add(caller: &Principal, request: &AddRelationRequest) -> Result<(), Fault> {
    let (from, to) = (request.from_ref.as_str(), request.to_ref.as_str());
    if from == to {
        return Err(PartyError::RelationNotValid.into());
    }
    if !is_person(caller) {
        return if owns(caller, request.kind) {
            Ok(())
        } else {
            Err(PartyError::CallerNotAllowed.into())
        };
    }
    if is_own(caller, from) {
        return Err(PartyError::RelationNotValid.into());
    }
    // Nobody who acts for another lets a third one act for them.
    if request.kind == Kind::HelperOf && (caller.acting_for().is_some() || !is_own(caller, to)) {
        return Err(PartyError::NoRightToAct.into());
    }
    let offered = !matches!(
        request.kind,
        Kind::OwnerOf | Kind::DirectorOf | Kind::GuardianOf | Kind::SuperAgentOf
    );
    if offered && manages(caller, to) {
        Ok(())
    } else {
        Err(PartyError::NoRightToAct.into())
    }
}

fn rights_of(request: &AddRelationRequest) -> Result<Vec<String>, Fault> {
    let rights: Vec<String> = request.rights.iter().map(|r| r.as_str().into()).collect();
    let trusted = request.kind == Kind::TrustedPersonOf;
    if rights.len() > 10 || (trusted && rights.iter().any(|r| r != "confirm_payment")) {
        return Err(Fault::field("rights"));
    }
    Ok(rights)
}

/// Rights beyond looking need evidence (PTY-063).
fn acts(rights: &[String]) -> bool {
    rights.iter().any(|r| r != "view")
}

pub(crate) fn relation_of(stored: &Stored) -> Result<PartyRelation, Fault> {
    let (id, kind, from, to, rights, state, valid_from, valid_to, reason, ..) = stored;
    let kind = Kind::of(kind).ok_or(Fault::Damaged("kind"))?;
    let help = crate::helpers::read(kind, (stored.10.clone(), stored.11, &stored.12))?;
    let time = |t: &str| Instant::parse(t).map_err(|_| Fault::Damaged("time"));
    let entity = |t: &str| EntityRef::parse(t).map_err(|_| Fault::Damaged("entity"));
    Ok(PartyRelation {
        relation_id: relation_id(*id)?,
        kind,
        from_ref: entity(from)?,
        to_ref: entity(to)?,
        rights: rights
            .split_whitespace()
            .map(code)
            .collect::<Result<_, _>>()?,
        state: State::of(state).ok_or(Fault::Damaged("state"))?,
        valid_from: time(valid_from)?,
        valid_to: valid_to.as_deref().map(time).transpose()?,
        end_reason: reason.as_deref().map(code).transpose()?,
        help,
    })
}

pub(crate) fn relation_id(id: RowId) -> Result<RelationId, Fault> {
    RelationId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("relation id"))
}

impl Parties {
    async fn stored(&self, tx: &mut Tx<'_>, id: RowId) -> Result<Stored, Fault> {
        let found = tx.optional::<ReadRelation>((id,)).await?;
        Ok(found.ok_or(PartyError::PartyNotFound)?)
    }

    /// The instant at which a ward born on this day comes of age.
    async fn majority(&self, tx: &mut Tx<'_>, born: &str) -> Result<Instant, Fault> {
        let params = (
            born,
            i32::from(self.settings.majority_age),
            &*self.settings.time_zone,
        );
        let found = tx.optional::<MajorityEnd>(params).await?;
        let (end,) = found.ok_or(Fault::Damaged("majority"))?;
        Instant::parse(&end).map_err(|_| Fault::Damaged("time"))
    }

    /// Whether the person has come of age; the head must name the day of birth.
    pub(crate) async fn of_age(&self, tx: &mut Tx<'_>, party: PartyId) -> Result<bool, Fault> {
        let opened = self.opened(tx, party).await?;
        let sealed = opened
            .head
            .dob
            .as_deref()
            .filter(|_| opened.head.exact_birth());
        let sealed = sealed.ok_or(PartyError::StateNotAllowed)?;
        let born = unseal(&opened.protected, party, "party.dob", sealed)?;
        Ok(self.majority(tx, &born).await? <= self.clock.now())
    }

    pub(crate) async fn move_guardian_end(
        &self,
        tx: &mut Tx<'_>,
        ward: PartyId,
        born: &str,
    ) -> Result<(), Fault> {
        CalendarDate::parse(born).map_err(|_| Fault::field("date_of_birth"))?;
        let end = self.majority(tx, born).await?.to_string();
        tx.optional::<SetGuardianEnd>((row(ward), &end)).await?;
        Ok(())
    }

    /// The end of a guardianship: the birthday of majority of the ward.
    async fn guardian_end(&self, tx: &mut Tx<'_>, ward: PartyId) -> Result<Instant, Fault> {
        let opened = self.opened(tx, ward).await?;
        let exact = opened.head.kind == PartyKind::Person && opened.head.exact_birth();
        let sealed = opened.head.dob.as_deref().filter(|_| exact);
        let sealed = sealed.ok_or(PartyError::StateNotAllowed)?;
        let born = unseal(&opened.protected, ward, "party.dob", sealed)?;
        let end = self.majority(tx, &born).await?;
        if end <= self.clock.now() {
            return Err(PartyError::StateNotAllowed.into());
        }
        Ok(end)
    }

    async fn sealed_evidence(
        &self,
        tx: &mut Tx<'_>,
        from: PartyId,
        request: &AddRelationRequest,
    ) -> Result<Option<Vec<u8>>, Fault> {
        let evidence: Vec<&str> = request.evidence.iter().map(clear).collect();
        let key = self.locked_key(tx, from, KeyKind::Protected).await?;
        (!evidence.is_empty())
            .then(|| seal(&key, from, "relation.evidence", &evidence.join("\n")))
            .transpose()
    }

    /// The two ends of a relation: a party, and a party or an outlet.
    async fn ends(
        &self,
        tx: &mut Tx<'_>,
        request: &AddRelationRequest,
    ) -> Result<(PartyId, Option<PartyId>), Fault> {
        let from = PartyId::parse(request.from_ref.as_str());
        let from = from.map_err(|_| Fault::field("from_ref"))?;
        let from = self.survivor(tx, from).await?;
        let to = match PartyId::parse(request.to_ref.as_str()) {
            Ok(to) => Some(self.survivor(tx, to).await?),
            Err(_) => None,
        };
        let outlet = matches!(
            request.kind,
            Kind::OperatesOutlet | Kind::AssistantOf | Kind::CashierOf
        );
        if to.is_none() && !(outlet && request.to_ref.as_str().starts_with("agt_")) {
            return Err(Fault::field("to_ref"));
        }
        Ok((from, to))
    }

    /// Offers or records a relation.
    ///
    /// # Errors
    /// `WLT-1315` for itself, a second relation of the kind or a cycle of ownership.
    pub(crate) async fn add_relation_in(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AddRelation>,
        request: &AddRelationRequest,
    ) -> Result<AddRelationResponse, Fault> {
        let caller = admitted.principal();
        may_add(caller, request)?;
        let kind = request.kind;
        helpers::approved(admitted, kind)?;
        let help = helpers::terms(request)?;
        let (from, to) = self.ends(tx, request).await?;
        let rights = rights_of(request)?;
        let document = helpers::by_document(caller, request);
        if kind == Kind::HelperOf {
            self.helper_until(document, request.valid_to)?;
            let owner = to.ok_or(Fault::field("to_ref"))?;
            self.both_proven(tx, [from, owner]).await?;
            if document && request.evidence.is_empty() {
                return Err(PartyError::ProofMissing.into());
            }
        }
        let now = self.clock.now();
        let valid_from = request.valid_from.unwrap_or(now);
        let mut valid_to = request.valid_to;
        if kind == Kind::GuardianOf {
            let ward = to.ok_or(Fault::field("to_ref"))?;
            let end = self.guardian_end(tx, ward).await?;
            valid_to = Some(valid_to.map_or(end, |t| t.min(end)));
        }
        if valid_to.is_some_and(|t| t <= now || t <= valid_from) {
            return Err(Fault::field("valid_to"));
        }
        let proven = !request.evidence.is_empty();
        let active = (document || !needs_acceptance(kind))
            && (proven || !acts(&rights))
            && valid_from <= now;
        let state = if active {
            State::Active
        } else {
            State::Proposed
        };
        let evidence = self.sealed_evidence(tx, from, request).await?;
        let id = RelationId::new(&*self.clock, &*self.random);
        let row_id = RowId::new(id.to_bytes());
        let from_ref = from.to_string();
        let to_ref = to.map_or_else(|| request.to_ref.as_str().to_owned(), |t| t.to_string());
        let (start, end) = (valid_from.to_string(), valid_to.map(|t| t.to_string()));
        let params = (
            row_id,
            kind.code(),
            row(from),
            &*from_ref,
            &*to_ref,
            to.map(row),
            &rights[..],
            &*start,
            end.as_deref(),
            evidence.as_deref(),
            state.code(),
            help.as_deref(),
        );
        let outcome = tx.optional::<AddRelationRow>(params).await?;
        match outcome.as_ref().map(|(o,)| o.as_str()) {
            Some("done") => {}
            Some("double" | "cycle") => return Err(PartyError::RelationNotValid.into()),
            _ => return Err(PartyError::PartyNotFound.into()),
        }
        let stored = self.stored(tx, row_id).await?;
        let relation = relation_of(&stored)?;
        if active {
            self.tell_added(tx, &relation, request.reason_code.clone())
                .await?;
        }
        Ok(AddRelationResponse { relation })
    }

    async fn tell_added(
        &self,
        tx: &mut Tx<'_>,
        relation: &PartyRelation,
        reason_code: Option<kit_contract::Code>,
    ) -> Result<(), Fault> {
        let event = PartyRelationAdded {
            relation_id: relation.relation_id,
            kind: relation.kind,
            from_ref: relation.from_ref.clone(),
            to_ref: relation.to_ref.clone(),
            reason_code,
        };
        let subject = PartyId::parse(relation.from_ref.as_str());
        let subject = subject.map_err(|_| Fault::Damaged("party"))?;
        self.tell(tx, subject, PartyEvent::RelationAdded(event))
            .await
    }

    pub(crate) async fn tell_ended(
        &self,
        tx: &mut Tx<'_>,
        relation: (RowId, &str, &str, &str, &str),
    ) -> Result<(), Fault> {
        let (id, kind, from, to, reason) = relation;
        let entity = |t: &str| EntityRef::parse(t).map_err(|_| Fault::Damaged("entity"));
        let event = PartyRelationEnded {
            relation_id: relation_id(id)?,
            kind: Kind::of(kind).ok_or(Fault::Damaged("kind"))?,
            from_ref: entity(from)?,
            to_ref: entity(to)?,
            reason_code: Some(code(reason)?),
        };
        let subject = PartyId::parse(from).map_err(|_| Fault::Damaged("party"))?;
        self.tell(tx, subject, PartyEvent::RelationEnded(event))
            .await
    }

    /// Accepts a proposed relation.
    ///
    /// # Errors
    /// `WLT-1302` when it is not proposed or has lapsed, `WLT-1319` without evidence.
    pub(crate) async fn accept_relation_in(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        request: &AcceptRelationRequest,
    ) -> Result<AcceptRelationResponse, Fault> {
        let id = RowId::new(request.relation_id.to_bytes());
        let stored = self.stored(tx, id).await?;
        let (proven, rights) = (stored.9, stored.4.clone());
        let relation = relation_of(&stored)?;
        let may = if needs_acceptance(relation.kind) {
            is_person(caller)
                && caller
                    .party()
                    .is_some_and(|p| p.to_string() == relation.from_ref.as_str())
        } else {
            !is_person(caller) && owns(caller, relation.kind)
        };
        if !may {
            return Err(PartyError::PartyNotFound.into());
        }
        let now = self.clock.now();
        let lifetime = self.settings.relation_proposal_lifetime.as_secs();
        let lifetime = i64::try_from(lifetime).map_err(|_| Fault::Damaged("lifetime"))?;
        let lapsed = tx
            .optional::<Lapsed>((id, lifetime, &now.to_string()))
            .await?;
        let over = lapsed.is_none_or(|(lapsed,)| lapsed)
            || relation.valid_to.is_some_and(|t| t <= now)
            || relation.valid_from > now;
        if relation.state != State::Proposed || over {
            return Err(PartyError::StateNotAllowed.into());
        }
        let rights: Vec<String> = rights.split_whitespace().map(str::to_owned).collect();
        // What the owner of a helper has approved is the evidence of its rights.
        if relation.kind == Kind::HelperOf {
            let owner = PartyId::parse(relation.to_ref.as_str());
            let owner = owner.map_err(|_| Fault::Damaged("party"))?;
            let helper = PartyId::parse(relation.from_ref.as_str());
            let helper = helper.map_err(|_| Fault::Damaged("party"))?;
            self.helper_until(true, relation.valid_to)?;
            self.both_proven(tx, [helper, owner]).await?;
        } else if acts(&rights) && !proven {
            return Err(PartyError::ProofMissing.into());
        }
        let reason = request.reason_code.as_ref().map(kit_contract::Code::as_str);
        let params = (id, "proposed", "active", None);
        let moved = tx.optional::<MoveRelation>(params).await?;
        if moved.is_none_or(|(m,)| m != "true") {
            return Err(PartyError::StateNotAllowed.into());
        }
        let relation = relation_of(&self.stored(tx, id).await?)?;
        let reason = reason.map(code).transpose()?;
        self.tell_added(tx, &relation, reason).await?;
        Ok(AcceptRelationResponse { relation })
    }

    /// Ends, declines or withdraws a relation. Every side may end its own.
    ///
    /// # Errors
    /// `WLT-1300` for the relation of others, `WLT-1302` when it has ended.
    pub(crate) async fn end_relation_in(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::EndRelation>,
        request: &EndRelationRequest,
    ) -> Result<EndRelationResponse, Fault> {
        let caller = admitted.principal();
        let id = RowId::new(request.relation_id.to_bytes());
        let relation = relation_of(&self.stored(tx, id).await?)?;
        let (from, to) = (relation.from_ref.as_str(), relation.to_ref.as_str());
        // A ward does not end its guardianship, and ownership is not ended by a person.
        let checked = matches!(
            relation.kind,
            Kind::GuardianOf | Kind::OwnerOf | Kind::DirectorOf
        );
        let may = if is_person(caller) {
            !checked && (manages(caller, from) || manages(caller, to))
        } else if relation.kind == Kind::HelperOf {
            caller.caller() == Caller::Staff
        } else {
            owns(caller, relation.kind)
        };
        if !may {
            return Err(PartyError::PartyNotFound.into());
        }
        helpers::may_end(admitted, relation.kind)?;
        let reason = request.reason_code.as_str();
        let params = (id, "proposed active suspended", "ended", Some(reason));
        let moved = tx.optional::<MoveRelation>(params).await?;
        if moved.is_none_or(|(m,)| m != "true") {
            return Err(PartyError::StateNotAllowed.into());
        }
        self.tell_ended(tx, (id, relation.kind.code(), from, to, reason))
            .await?;
        let relation = relation_of(&self.stored(tx, id).await?)?;
        Ok(EndRelationResponse { relation })
    }
}

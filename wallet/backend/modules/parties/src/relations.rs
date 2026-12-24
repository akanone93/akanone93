// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Relations and rights (PTY-060 to PTY-065). Nobody gives himself a right: a person offers
//! a role towards itself to somebody else, and what needs acceptance only the other accepts.

use kit_contract::{Caller, EntityRef, Module, Principal, Token};
use kit_db::{Cause, Context, RowId, Tx};
use kit_ids::{CalendarDate, Instant, PartyId, RelationId};

use crate::keys::KeyKind;
use crate::module::{party_of, row};
use crate::queries::{
    AddRelationRow, CheckRightRow, EndDue, EndForParty, GuardianNotices, Lapsed, ListRelationRows,
    MajorityEnd, MoveRelation, ReadRelation, SetGuardianEnd,
};
use crate::reading::code;
use crate::register::clear;
use crate::seal::{seal, unseal};
use crate::{
    AcceptRelationRequest, AcceptRelationResponse, AddRelationRequest, AddRelationResponse,
    CheckRightRequest, CheckRightResponse, EndRelationRequest, EndRelationResponse, Fault,
    ListRelationsRequest, ListRelationsResponse, Parties, PartyError, PartyEvent,
    PartyGuardianshipEnding, PartyKind, PartyRelation, PartyRelationAdded, PartyRelationEnded,
    PartyRelationKind as Kind, PartyRelationState as State,
};

/// A stored relation as the queries return it.
type Stored = (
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
);

/// The kinds that begin only when the other party accepts.
const fn needs_acceptance(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::JointHolderOf | Kind::MemberOf | Kind::NomineeOf | Kind::TrustedPersonOf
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
    }
}

fn is_person(caller: &Principal) -> bool {
    matches!(
        caller.caller(),
        Caller::Customer | Caller::Agent | Caller::Business
    )
}

/// Whether the reference is the person or what it acts for.
fn is_own(caller: &Principal, reference: &str) -> bool {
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
    let offered = !matches!(
        request.kind,
        Kind::OwnerOf | Kind::DirectorOf | Kind::GuardianOf | Kind::SuperAgentOf
    );
    if offered && is_own(caller, to) {
        Ok(())
    } else {
        Err(PartyError::NoRightToAct.into())
    }
}

/// Rights beyond looking need evidence (PTY-063).
fn acts(rights: &[String]) -> bool {
    rights.iter().any(|r| r != "view")
}

fn relation_of(stored: Stored) -> Result<PartyRelation, Fault> {
    let (id, kind, from, to, rights, state, valid_from, valid_to, reason, _) = stored;
    let time = |t: &str| Instant::parse(t).map_err(|_| Fault::Damaged("time"));
    let entity = |t: &str| EntityRef::parse(t).map_err(|_| Fault::Damaged("entity"));
    Ok(PartyRelation {
        relation_id: relation_id(id)?,
        kind: Kind::of(&kind).ok_or(Fault::Damaged("kind"))?,
        from_ref: entity(&from)?,
        to_ref: entity(&to)?,
        rights: rights
            .split_whitespace()
            .map(code)
            .collect::<Result<_, _>>()?,
        state: State::of(&state).ok_or(Fault::Damaged("state"))?,
        valid_from: time(&valid_from)?,
        valid_to: valid_to.as_deref().map(time).transpose()?,
        end_reason: reason.as_deref().map(code).transpose()?,
    })
}

fn relation_id(id: RowId) -> Result<RelationId, Fault> {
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
            self.settings.time_zone,
        );
        let found = tx.optional::<MajorityEnd>(params).await?;
        let (end,) = found.ok_or(Fault::Damaged("majority"))?;
        Instant::parse(&end).map_err(|_| Fault::Damaged("time"))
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

    /// Offers or records a relation.
    ///
    /// # Errors
    /// `WLT-1315` for itself, a second relation of the kind or a cycle of ownership.
    pub(crate) async fn add_relation_in(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        request: &AddRelationRequest,
    ) -> Result<AddRelationResponse, Fault> {
        may_add(caller, request)?;
        let kind = request.kind;
        let from = PartyId::parse(request.from_ref.as_str());
        let from = from.map_err(|_| Fault::field("from_ref"))?;
        let from = self.survivor(tx, from).await?;
        let to = match PartyId::parse(request.to_ref.as_str()) {
            Ok(to) => Some(self.survivor(tx, to).await?),
            Err(_) => None,
        };
        let outlet = matches!(
            kind,
            Kind::OperatesOutlet | Kind::AssistantOf | Kind::CashierOf
        );
        if to.is_none() && !(outlet && request.to_ref.as_str().starts_with("agt_")) {
            return Err(Fault::field("to_ref"));
        }
        let rights: Vec<String> = request.rights.iter().map(|r| r.as_str().into()).collect();
        let trusted = kind == Kind::TrustedPersonOf;
        if rights.len() > 10 || (trusted && rights.iter().any(|r| r != "confirm_payment")) {
            return Err(Fault::field("rights"));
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
        let active = !needs_acceptance(kind) && (proven || !acts(&rights)) && valid_from <= now;
        let state = if active {
            State::Active
        } else {
            State::Proposed
        };
        let evidence: Vec<&str> = request.evidence.iter().map(clear).collect();
        let key = self.locked_key(tx, from, KeyKind::Protected).await?;
        let evidence = proven
            .then(|| seal(&key, from, "relation.evidence", &evidence.join("\n")))
            .transpose()?;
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
        );
        let outcome = tx.optional::<AddRelationRow>(params).await?;
        match outcome.as_ref().map(|(o,)| o.as_str()) {
            Some("done") => {}
            Some("double" | "cycle") => return Err(PartyError::RelationNotValid.into()),
            _ => return Err(PartyError::PartyNotFound.into()),
        }
        let stored = self.stored(tx, row_id).await?;
        let relation = relation_of(stored)?;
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

    async fn tell_ended(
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
        let relation = relation_of(stored)?;
        let may = if needs_acceptance(relation.kind) {
            is_person(caller) && is_own(caller, relation.from_ref.as_str())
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
        if acts(&rights) && !proven {
            return Err(PartyError::ProofMissing.into());
        }
        let reason = request.reason_code.as_ref().map(kit_contract::Code::as_str);
        let params = (id, "proposed", "active", None);
        let moved = tx.optional::<MoveRelation>(params).await?;
        if moved.is_none_or(|(m,)| m != "true") {
            return Err(PartyError::StateNotAllowed.into());
        }
        let relation = relation_of(self.stored(tx, id).await?)?;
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
        caller: &Principal,
        request: &EndRelationRequest,
    ) -> Result<EndRelationResponse, Fault> {
        let id = RowId::new(request.relation_id.to_bytes());
        let relation = relation_of(self.stored(tx, id).await?)?;
        let (from, to) = (relation.from_ref.as_str(), relation.to_ref.as_str());
        let may = if is_person(caller) {
            is_own(caller, from) || is_own(caller, to)
        } else {
            owns(caller, relation.kind)
        };
        if !may {
            return Err(PartyError::PartyNotFound.into());
        }
        let reason = request.reason_code.as_str();
        let params = (id, "proposed active suspended", "ended", Some(reason));
        let moved = tx.optional::<MoveRelation>(params).await?;
        if moved.is_none_or(|(m,)| m != "true") {
            return Err(PartyError::StateNotAllowed.into());
        }
        self.tell_ended(tx, (id, relation.kind.code(), from, to, reason))
            .await?;
        let relation = relation_of(self.stored(tx, id).await?)?;
        Ok(EndRelationResponse { relation })
    }

    /// Ends every relation of a party and tells each.
    pub(crate) async fn end_all(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        reason: &'static str,
        keep_nominees: bool,
    ) -> Result<(), Fault> {
        let params = (row(party), reason, keep_nominees);
        for (id, kind, from, to, reason) in tx.all::<EndForParty>(params).await? {
            self.tell_ended(tx, (id, &kind, &from, &to, &reason))
                .await?;
        }
        Ok(())
    }

    /// Ends what has run out and gives the notice before majority, once (PTY-065).
    pub(crate) async fn advance_relations(&self, tx: &mut Tx<'_>) -> Result<(), Fault> {
        let now = self.clock.now().to_string();
        let days = i32::from(self.settings.majority_notice_days);
        for (id, ward, ends_on) in tx.all::<GuardianNotices>((&now, days)).await? {
            let ward_id = party_of(ward)?;
            let event = PartyGuardianshipEnding {
                relation_id: relation_id(id)?,
                ward_id,
                ends_on: CalendarDate::parse(&ends_on).map_err(|_| Fault::Damaged("date"))?,
            };
            self.tell(tx, ward_id, PartyEvent::GuardianshipEnding(event))
                .await?;
        }
        let lifetime = self.settings.relation_proposal_lifetime.as_secs();
        let lifetime = i64::try_from(lifetime).map_err(|_| Fault::Damaged("lifetime"))?;
        for (id, kind, from, to, reason) in tx.all::<EndDue>((&now, lifetime)).await? {
            self.tell_ended(tx, (id, &kind, &from, &to, &reason))
                .await?;
        }
        Ok(())
    }

    /// Relations of a party or an outlet.
    ///
    /// # Errors
    /// `WLT-1300` for a person who asks for those of others.
    pub(crate) async fn list_relations_in(
        &self,
        ctx: &mut Context,
        caller: &Principal,
        request: &ListRelationsRequest,
    ) -> Result<ListRelationsResponse, Fault> {
        let entity = request.entity_ref.as_str();
        if is_person(caller) && !is_own(caller, entity) {
            return Err(PartyError::PartyNotFound.into());
        }
        let size =
            usize::try_from(request.page_size.clamp(1, 100)).map_err(|_| Fault::Damaged("size"))?;
        let after = match &request.page_token {
            Some(token) => {
                let id = RelationId::parse(token.as_str());
                RowId::new(id.map_err(|_| Fault::field("page_token"))?.to_bytes())
            }
            None => RowId::new([0; 16]),
        };
        let state = request.state.map(State::code);
        let limit = i64::try_from(size).map_err(|_| Fault::Damaged("size"))?;
        let rows = ctx
            .transaction_boxed(Cause::operation("party.ListRelations"), |tx| {
                Box::pin(async move {
                    let params = (entity, state, after, limit);
                    Ok::<_, Fault>(tx.all::<ListRelationRows>(params).await?)
                })
            })
            .await?;
        let full = rows.len() == size;
        let relations: Vec<PartyRelation> = rows
            .into_iter()
            .map(relation_of)
            .collect::<Result<_, _>>()?;
        let next = relations.last().filter(|_| full);
        let next = next
            .map(|r| Token::parse(&r.relation_id.to_string()))
            .transpose()
            .map_err(|_| Fault::Damaged("token"))?;
        Ok(ListRelationsResponse {
            relations,
            next_page_token: next,
            as_of: self.clock.now(),
        })
    }

    /// Whether a party may act for another: an active relation within its validity between
    /// parties that are active, read now (PTY-060, PTY-061).
    ///
    /// # Errors
    /// `WLT-1300` for an unknown party, else `WLT-1318`.
    pub(crate) async fn check_right_in(
        &self,
        ctx: &mut Context,
        request: &CheckRightRequest,
    ) -> Result<CheckRightResponse, Fault> {
        let now = self.clock.now().to_string();
        ctx.transaction_boxed(Cause::operation("party.CheckRight"), |tx| {
            let now = &now;
            Box::pin(async move {
                let party = self.survivor(tx, request.party_id).await?;
                self.head(tx, party).await?;
                let whom = match PartyId::parse(request.for_ref.as_str()) {
                    Ok(whom) => self.survivor(tx, whom).await?.to_string(),
                    Err(_) => request.for_ref.as_str().to_owned(),
                };
                let params = (row(party), &*whom, request.right.as_str(), &**now);
                let found = tx.optional::<CheckRightRow>(params).await?;
                let (id, valid_to) = found.ok_or(PartyError::NoRightToAct)?;
                let valid_to = valid_to
                    .map(|t| Instant::parse(&t).map_err(|_| Fault::Damaged("time")))
                    .transpose()?;
                Ok(CheckRightResponse {
                    relation_id: relation_id(id)?,
                    valid_to,
                })
            })
        })
        .await
    }
}

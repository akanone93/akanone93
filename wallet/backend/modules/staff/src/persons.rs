// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Persons (STF-010, STF-012, STF-014).

use kit_flow::{Boundary, Moment};
use std::sync::Arc;

use kit_contract::{Admitted, PersonalText, Token};
use kit_db::{Cause, Context, RowId, Tx};
use kit_ids::{PartyId, StaffId};

use crate::changes::{code, key_changed, person_changed, session_ended};
use crate::fault::Fault;
use crate::keys::key_view;
use crate::module::{Core, asking, id, staff_row, standing, two};
use crate::queries::{
    AddPerson, AssignmentsOf, EndSessions, KeysOfPerson, ListPersons, LiveSessions, Person,
    PersonRow, SetState,
};
use crate::rights::assignment_view;
use crate::{
    ActivatePersonRequest, ActivatePersonResponse, EndPersonRequest, EndPersonResponse,
    GetPersonRequest, GetPersonResponse, InvitePersonRequest, InvitePersonResponse,
    ListPeopleRequest, ListPeopleResponse, Outside, ResumePersonRequest, ResumePersonResponse,
    StaffError, StaffGroup, StaffPerson, StaffPersonState, SuspendPersonRequest,
    SuspendPersonResponse, op,
};

/// Names and contacts are shown to colleagues, and tokens of pages are read.
pub(crate) struct Shown;

impl kit_class::Purpose for Shown {
    fn name(&self) -> &'static str {
        "staff.directory"
    }
}

/// Cuts a page that was read with one row too many and names where the next one begins.
pub(crate) fn next_page<T>(
    rows: &mut Vec<T>,
    size: i64,
    name: impl Fn(&T) -> Result<String, Fault>,
) -> Result<Option<Token>, Fault> {
    let size = usize::try_from(size).map_err(|_| Fault::Damaged)?;
    if rows.len() <= size {
        return Ok(None);
    }
    rows.truncate(size);
    let last = rows.last().map(name).transpose()?;
    let token = last.map(|last| Token::parse(&last).map_err(|_| Fault::Damaged));
    token.transpose()
}

pub(crate) fn place(person: RowId, column: &str) -> Vec<u8> {
    [person.as_bytes().as_slice(), column.as_bytes()].concat()
}

/// Nobody brings the own self back, whatever rights are asked for.
pub(crate) fn not_self(
    admitted: &Admitted<op::ResumePerson>,
    request: &ResumePersonRequest,
) -> Result<(), Fault> {
    let (by, with) = two(admitted)?;
    if request.person_id == by || request.person_id == with {
        return Err(StaffError::SamePerson.into());
    }
    Ok(())
}

pub(crate) fn version(etag: &Token) -> Result<i64, Fault> {
    etag.as_str().parse().map_err(|_| Fault::invalid("etag"))
}

impl<O: Outside + 'static> Core<O> {
    fn view(&self, row: PersonRow) -> Result<StaffPerson, Fault> {
        let (person, name, email, phone, unit, at, group, directory, party, state, number, used) =
            row;
        let read = |sealed: &[u8], column: &str| {
            let text = self.secrets.open(&place(person, column), sealed)?;
            Ok::<_, Fault>(PersonalText::new(text))
        };
        let party = party.map(|party| id(party, PartyId::from_bytes));
        Ok(StaffPerson {
            id: id(person, StaffId::from_bytes)?,
            name: read(&name, "name")?,
            work_email: read(&email, "work_email")?,
            work_phone: read(&phone, "work_phone")?,
            unit: code(&unit)?,
            place: code(&at)?,
            group: StaffGroup::of(&group).ok_or(Fault::Damaged)?,
            directory_ref: directory.as_deref().map(code).transpose()?,
            state: StaffPersonState::of(&state).ok_or(Fault::Damaged)?,
            party_id: party.transpose()?,
            role_codes: Vec::new(),
            last_used_at: used.map(|at| at.0),
            etag: Token::parse(&number.to_string()).map_err(|_| Fault::Damaged)?,
        })
    }

    pub(crate) async fn person(
        &self,
        tx: &mut Tx<'_>,
        person: StaffId,
    ) -> Result<StaffPerson, Fault> {
        let row = tx.optional::<Person>((staff_row(person),)).await?;
        let row = row.ok_or(Fault::General(kit_errors::GeneralError::NotFound))?;
        self.view(row)
    }

    pub(crate) async fn invite_person(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::InvitePerson>,
        request: &InvitePersonRequest,
    ) -> Result<InvitePersonResponse, Fault> {
        let (by, with) = two(admitted)?;
        self.rules(tx).await?.fresh()?;
        standing(tx, &[by, with], None).await?;
        let person = StaffId::new(&*self.clock, &*self.random);
        let row = staff_row(person);
        let seal = |text: &PersonalText, column: &str| {
            let text = text.reveal_for(&Shown);
            self.secrets.seal(&place(row, column), text.as_bytes())
        };
        let name = seal(&request.name, "name")?;
        let email = seal(&request.work_email, "work_email")?;
        let phone = seal(&request.work_phone, "work_phone")?;
        let party = request.party_id.map(|party| RowId::new(party.to_bytes()));
        let params = (
            row,
            name.as_slice(),
            email.as_slice(),
            phone.as_slice(),
            request.unit.as_str(),
            request.place.as_str(),
            request.group.code(),
            request
                .directory_ref
                .as_ref()
                .map(kit_contract::Code::as_str),
            party,
            staff_row(by),
            staff_row(with),
        );
        // The entry of the directory belongs to another person already.
        tx.optional::<AddPerson>(params)
            .await?
            .ok_or(Fault::invalid("directory_ref"))?;
        person_changed(
            tx,
            person,
            (None, StaffPersonState::Invited),
            &by.to_string(),
        )
        .await?;
        Ok(InvitePersonResponse {
            person: self.person(tx, person).await?,
        })
    }

    pub(crate) async fn activate_person(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ActivatePerson>,
        request: &ActivatePersonRequest,
    ) -> Result<ActivatePersonResponse, Fault> {
        let (by, with) = two(admitted)?;
        let rules = self.rules(tx).await?;
        rules.fresh()?;
        if !request.present_with_document {
            return Err(Fault::invalid("present_with_document"));
        }
        match request.keys.len() {
            0 | 1 => return Err(StaffError::TwoKeysNeeded.into()),
            2 => {}
            _ => return Err(Fault::invalid("keys")),
        }
        let person = request.person_id;
        standing(tx, &[by, with], Some(person)).await?;
        let found = self.person(tx, person).await?;
        if found.state != StaffPersonState::Invited {
            return Err(StaffError::PersonNotActive.into());
        }
        if version(&found.etag)? != version(&request.etag)? {
            return Err(Fault::General(kit_errors::GeneralError::ChangedMeanwhile));
        }
        let mut keys = Vec::new();
        // Exactly two, so two statements.
        for registration in &request.keys {
            let key = self.enrol(tx, &rules, (person, by, with), (&found.etag, registration));
            let key = key.await?;
            key_changed(tx, (person, key.id), "added").await?;
            keys.push(key);
        }
        tx.run::<SetState>((staff_row(person), "active")).await?;
        let step = (Some(StaffPersonState::Invited), StaffPersonState::Active);
        person_changed(tx, person, step, &by.to_string()).await?;
        Ok(ActivatePersonResponse {
            person: self.person(tx, person).await?,
            keys,
        })
    }

    pub(crate) async fn resume_person(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ResumePerson>,
        request: &ResumePersonRequest,
    ) -> Result<ResumePersonResponse, Fault> {
        let (by, with) = two(admitted)?;
        self.rules(tx).await?.fresh()?;
        let person = request.person_id;
        if person == by || person == with {
            return Err(StaffError::SamePerson.into());
        }
        standing(tx, &[by, with], Some(person)).await?;
        let found = self.person(tx, person).await?;
        if found.state != StaffPersonState::Suspended {
            return Err(StaffError::PersonNotActive.into());
        }
        if version(&found.etag)? != version(&request.etag)? {
            return Err(Fault::General(kit_errors::GeneralError::ChangedMeanwhile));
        }
        let keys = tx.all::<KeysOfPerson>((staff_row(person),)).await?;
        if keys.iter().filter(|key| key.5 == "active").count() < 2 {
            return Err(StaffError::TwoKeysNeeded.into());
        }
        tx.run::<SetState>((staff_row(person), "active")).await?;
        let step = (Some(StaffPersonState::Suspended), StaffPersonState::Active);
        person_changed(tx, person, step, &by.to_string()).await?;
        Ok(ResumePersonResponse {
            person: self.person(tx, person).await?,
        })
    }

    /// The state of a person, without opening any sealed value: stopping depends on none.
    pub(crate) async fn state_of(
        &self,
        tx: &mut Tx<'_>,
        person: StaffId,
    ) -> Result<StaffPersonState, Fault> {
        let row = tx.optional::<Person>((staff_row(person),)).await?;
        let row = row.ok_or(Fault::General(kit_errors::GeneralError::NotFound))?;
        StaffPersonState::of(&row.9).ok_or(Fault::Damaged)
    }

    /// Takes a person out of work, with every session, in the transaction at hand. Stopping
    /// works also while the settings are old.
    pub(crate) async fn take_away(
        &self,
        tx: &mut Tx<'_>,
        person: StaffId,
        (to, by): (StaffPersonState, &str),
    ) -> Result<(), Fault> {
        let from = self.state_of(tx, person).await?;
        let to = match (from, to) {
            (StaffPersonState::Left, StaffPersonState::Left)
            | (StaffPersonState::Suspended, StaffPersonState::Suspended) => return Ok(()),
            (StaffPersonState::Active, to) => to,
            (_, StaffPersonState::Left) => StaffPersonState::Left,
            _ => return Err(StaffError::PersonNotActive.into()),
        };
        let row = staff_row(person);
        let open = tx.all::<LiveSessions>((row,)).await?;
        let open: Vec<RowId> = open.into_iter().map(|(session,)| session).collect();
        for (ended,) in tx.all::<EndSessions>((&open,)).await? {
            let session = id(ended, kit_ids::SessionId::from_bytes)?;
            session_ended(tx, (person, session), "person_stopped").await?;
        }
        tx.run::<SetState>((row, to.code())).await?;
        person_changed(tx, person, (Some(from), to), by).await
    }

    pub(crate) async fn suspend_person(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SuspendPerson>,
        request: &SuspendPersonRequest,
    ) -> Result<SuspendPersonResponse, Fault> {
        let (by, _) = asking(admitted)?;
        standing(tx, &[by], Some(request.person_id)).await?;
        let to = (StaffPersonState::Suspended, &*by.to_string());
        self.take_away(tx, request.person_id, to).await?;
        Ok(SuspendPersonResponse {
            person: self.person(tx, request.person_id).await?,
        })
    }

    pub(crate) async fn end_person(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::EndPerson>,
        request: &EndPersonRequest,
    ) -> Result<EndPersonResponse, Fault> {
        let (by, _) = asking(admitted)?;
        standing(tx, &[by], Some(request.person_id)).await?;
        let to = (StaffPersonState::Left, &*by.to_string());
        self.take_away(tx, request.person_id, to).await?;
        Ok(EndPersonResponse {
            person: self.person(tx, request.person_id).await?,
        })
    }

    pub(crate) async fn list_people(
        self: Arc<Self>,
        ctx: &mut Context,
        admitted: &Admitted<op::ListPeople>,
        request: ListPeopleRequest,
    ) -> Result<ListPeopleResponse, Fault> {
        let size = i64::from(request.page_size.unwrap_or(50).clamp(1, 100));
        let after = match &request.page_token {
            Some(token) => StaffId::parse(token.as_str())
                .map_err(|_| Fault::invalid("page_token"))?
                .to_bytes(),
            None => [0; 16],
        };
        let (who, _) = asking(admitted)?;
        let core = Arc::clone(&self);
        self.boundaries.step_boundary(Boundary::new(
            "staff.persons",
            "list_people 1",
            Moment::BeforeChange,
        ));
        let mut rows = ctx
            .transaction_boxed(Cause::operation("staff.ListPeople"), move |tx| {
                let (core, request) = (Arc::clone(&core), request.clone());
                Box::pin(async move {
                    core.reader::<op::ListPeople>(tx, who).await?;
                    let unit = request.unit.as_ref().map(kit_contract::Code::as_str);
                    let state = request.state.map(StaffPersonState::code);
                    let more = size.saturating_add(1);
                    let params = (unit, state, RowId::new(after), more);
                    Ok::<_, Fault>(tx.all::<ListPersons>(params).await?)
                })
            })
            .await?;
        let next = next_page(&mut rows, size, |row| {
            id(row.0, StaffId::from_bytes).map(|person| person.to_string())
        })?;
        Ok(ListPeopleResponse {
            people: rows
                .into_iter()
                .map(|row| self.view(row))
                .collect::<Result<_, _>>()?,
            next_page_token: next,
            as_of: self.clock.now(),
        })
    }

    pub(crate) async fn get_person(
        self: Arc<Self>,
        ctx: &mut Context,
        admitted: &Admitted<op::GetPerson>,
        request: GetPersonRequest,
    ) -> Result<GetPersonResponse, Fault> {
        let (who, _) = asking(admitted)?;
        let core = Arc::clone(&self);
        let person = request.person_id;
        self.boundaries.step_boundary(Boundary::new(
            "staff.persons",
            "get_person 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("staff.GetPerson"), move |tx| {
            let core = Arc::clone(&core);
            Box::pin(async move {
                core.reader::<op::GetPerson>(tx, who).await?;
                let mut found = core.person(tx, person).await?;
                let rows = tx.all::<AssignmentsOf>((staff_row(person),)).await?;
                let assignments: Vec<_> = rows
                    .into_iter()
                    .map(assignment_view)
                    .collect::<Result<_, _>>()?;
                found.role_codes = assignments.iter().map(|a| a.role_code.clone()).collect();
                let keys = tx.all::<KeysOfPerson>((staff_row(person),)).await?;
                let keys = keys.iter().map(|key| key_view(person, key));
                Ok::<_, Fault>(GetPersonResponse {
                    person: found,
                    keys: keys.collect::<Result<_, _>>()?,
                    assignments,
                })
            })
        })
        .await
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Complaints of customers and their entry by others (SUP-040 to SUP-043): taken with a number
//! and a date of answer, read and withdrawn by their owner only.

use kit_contract::{Admitted, Caller, Channel, Code, Principal, UuidText};
use kit_db::{At, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{ComplaintId, Instant, MovementId, MovementReference, PartyId, StaffId};

use crate::case_view::{CaseRow, case_of_row, case_row, number_of, reference_of, view};
use crate::convo::{note, owner};
use crate::fault::Fault;
use crate::once::Once;
use crate::queries::{
    AddStatement, CaseStatements, ComplaintOf, LockComplaint, OpenCase, QueueCase, ReplyCase,
    SetAbout, WithdrawCase,
};
use crate::seal::note_text;
use crate::secrets::{masked, refused};
use crate::tell;
use crate::{
    About, AnswerQuestionRequest, AnswerQuestionResponse, Deadline, GetComplaintRequest,
    GetComplaintResponse, OpenComplaintForRequest, OpenComplaintForResponse, OpenComplaintRequest,
    OpenComplaintResponse, Ports, RegisterComplaintRequest, RegisterComplaintResponse, Settings,
    SupportComplaint, SupportComplaintReceived, SupportError, SupportEvent, SupportModule,
    SupportSource, SupportStatement, SupportUnit, WithdrawComplaintRequest,
    WithdrawComplaintResponse, op,
};

/// A complaint that is about to be stored.
struct Entry<'a> {
    owner: String,
    party: PartyId,
    by: String,
    source: SupportSource,
    category: &'a Code,
    movement: Option<MovementId>,
    text: String,
    confirmation: Option<&'a UuidText>,
    received: Instant,
}

/// The deadline of a category, or the one that the country gives for `all` that it does not
/// name; without either the category does not exist.
pub(crate) fn deadline<'a>(settings: &'a Settings, category: &str) -> Option<&'a Deadline> {
    let of = |name: &str| {
        let mut all = settings.complaint_deadlines.iter();
        all.find(|d| d.category.as_str() == name)
    };
    of(category).or_else(|| of("all"))
}

/// For whom a person complains: the party for which the person acts, or the own one.
pub(crate) fn mine(principal: &Principal) -> Result<(String, PartyId), Fault> {
    let (owner, person) = owner(principal)?;
    let party = PartyId::parse(&owner).unwrap_or(person);
    Ok((owner, party))
}

fn source_of(principal: &Principal) -> SupportSource {
    match (principal.caller(), principal.channel()) {
        (Caller::Agent, _) => SupportSource::Agent,
        (_, Channel::Ussd) => SupportSource::Ussd,
        (_, Channel::Business) => SupportSource::Business,
        _ => SupportSource::App,
    }
}

impl<P: Ports> SupportModule<P> {
    pub(crate) async fn case_of(&self, tx: &mut Tx<'_>, id: RowId) -> Result<CaseRow, Fault> {
        let row = tx.optional::<ComplaintOf>((id,)).await?;
        row.map(case_of_row).ok_or_else(Fault::not_found)
    }

    /// Locks the complaint and reads it.
    pub(crate) async fn locked_case(
        &self,
        tx: &mut Tx<'_>,
        id: ComplaintId,
    ) -> Result<CaseRow, Fault> {
        tx.lock::<LockComplaint>(&[case_row(id)]).await?;
        self.case_of(tx, case_row(id)).await
    }

    /// The own complaint, locked; the one of somebody else does not exist.
    pub(crate) async fn own_case(
        &self,
        tx: &mut Tx<'_>,
        principal: &Principal,
        id: ComplaintId,
    ) -> Result<CaseRow, Fault> {
        let (owner, _) = owner(principal)?;
        let row = self.locked_case(tx, id).await?;
        if row.owner != owner {
            return Err(Fault::not_found());
        }
        Ok(row)
    }

    /// The written answers of a complaint.
    pub(crate) async fn answers(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
    ) -> Result<Vec<SupportStatement>, Fault> {
        let rows = tx.all::<CaseStatements>((id,)).await?;
        let mut answers = Vec::new();
        for (statement, body, at) in rows {
            answers.push(SupportStatement {
                side: Code::parse("institution").map_err(|_| Fault::Damaged("side"))?,
                text: note(&self.keys.open_text(statement, &body)?)?,
                created_at: at.0,
            });
        }
        Ok(answers)
    }

    pub(crate) async fn view_of_case(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
    ) -> Result<SupportComplaint, Fault> {
        let row = self.case_of(tx, id).await?;
        let answers = self.answers(tx, id).await?;
        view(&row, answers)
    }

    /// Stores a complaint with its number and date of answer, tells of it and asks for its
    /// queue item, all in one transaction (SUP-041).
    async fn enter(
        &self,
        tx: &mut Tx<'_>,
        settings: &Settings,
        entry: Entry<'_>,
    ) -> Result<(ComplaintId, String, Instant), Fault> {
        let deadline = deadline(settings, entry.category.as_str());
        let deadline = deadline.ok_or(Fault::invalid("category"))?;
        let calendar = settings.calendar.as_ref().ok_or_else(Fault::unanswered)?;
        let (days, business) = (deadline.days, deadline.business_days);
        let due = crate::dates::due(calendar, entry.received, days, business)
            .ok_or_else(Fault::unanswered)?;
        let about = self
            .ports
            .complained_about(entry.party, entry.movement, entry.category)
            .await
            .unwrap_or_default();
        let team = team_without(settings, &about)?;
        let id = ComplaintId::new(&*self.clock, &*self.random);
        let number = MovementReference::new(&*self.random)
            .to_string()
            .replace('-', "");
        let description = self.keys.seal(case_row(id), entry.text.as_bytes())?;
        let confirmation = entry.confirmation.map(crate::convo::row_from).transpose()?;
        let unit = if business {
            SupportUnit::BusinessDays
        } else {
            SupportUnit::CalendarDays
        };
        let params = (
            case_row(id),
            &*number,
            &*entry.owner,
            RowId::new(entry.party.to_bytes()),
            &*entry.by,
            entry.source.code(),
            entry.category.as_str(),
            entry.movement.map(|m| RowId::new(m.to_bytes())),
            &*description,
            confirmation,
            At(entry.received),
            At(due),
            unit.code(),
            i32::try_from(days).map_err(|_| Fault::unanswered())?,
            team,
            i64::from(settings.case_rate),
        );
        let answer = tx.optional::<OpenCase>(params).await?;
        match answer.ok_or(Fault::Damaged("answer"))? {
            (word, Some(open)) if word == "open" => {
                let number = number_of(&open)?;
                return Err(SupportError::ComplaintAlreadyOpen { number }.into());
            }
            (word, _) if word == "used" => return Err(Fault::invalid("confirmationId")),
            _ => {}
        }
        if about.staff.is_some() || about.team.is_some() {
            let staff = about.staff.map(|s| s.to_string());
            let team = about.team.as_ref().map(Code::as_str);
            tx.run::<SetAbout>((case_row(id), staff.as_deref(), team))
                .await?;
        }
        let event = SupportEvent::ComplaintReceived(SupportComplaintReceived {
            complaint_id: id,
            party_id: entry.party,
            number: reference_of(&number)?,
            category: entry.category.clone(),
            due_at: due,
        });
        tell::complaint(tx, id, event).await?;
        Ok((id, number, due))
    }

    pub(crate) async fn open_complaint_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::OpenComplaint>,
        request: OpenComplaintRequest,
    ) -> Result<OpenComplaintResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let settings = self.settings().await?;
        let principal = admitted.principal();
        let (owner, party) = mine(principal)?;
        if let Some(movement) = request.movement_id {
            match self.ports.owns_movement(&owner, movement).await {
                Some(true) => {}
                Some(false) => return Err(Fault::not_found()),
                None => return Err(Fault::unanswered()),
            }
        }
        let words = self.words(request.language.as_str()).await?;
        let entry = Entry {
            owner,
            party,
            by: principal.name(),
            source: source_of(principal),
            category: &request.category,
            movement: request.movement_id,
            text: masked(note_text(&request.description), words.as_ref()),
            confirmation: None,
            received: self.clock.now(),
        };
        let (id, ..) = self.enter(tx, &settings, entry).await?;
        let complaint = self.view_of_case(tx, case_row(id)).await?;
        let answer = OpenComplaintResponse { complaint };
        once.keep_about(&self.keys, tx, case_row(id), &answer)
            .await?;
        Ok(answer)
    }

    pub(crate) async fn open_complaint_for_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::OpenComplaintFor>,
        request: OpenComplaintForRequest,
    ) -> Result<OpenComplaintForResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let settings = self.settings().await?;
        let principal = admitted.principal();
        let agent = principal.party().ok_or_else(Fault::not_found)?;
        let confirmation = &request.confirmation_id;
        let party = request.party_id;
        match self
            .ports
            .customer_confirmed(confirmation, party, agent)
            .await
        {
            Some(true) => {}
            Some(false) => return Err(Fault::not_found()),
            None => return Err(Fault::unanswered()),
        }
        let entry = Entry {
            owner: party.to_string(),
            party,
            by: principal.name(),
            source: SupportSource::Agent,
            category: &request.category,
            movement: None,
            text: masked(note_text(&request.description), None),
            confirmation: Some(confirmation),
            received: self.clock.now(),
        };
        let (id, number, _) = self.enter(tx, &settings, entry).await?;
        let answer = OpenComplaintForResponse {
            number: number_of(&number)?,
        };
        once.keep_about(&self.keys, tx, case_row(id), &answer)
            .await?;
        Ok(answer)
    }

    pub(crate) async fn register_complaint_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RegisterComplaint>,
        request: RegisterComplaintRequest,
    ) -> Result<RegisterComplaintResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let settings = self.settings().await?;
        let staff: StaffId = admitted
            .principal()
            .staff_id()
            .ok_or_else(Fault::not_found)?;
        let party = request.party_id;
        self.not_conflicted(staff, RowId::new(party.to_bytes()))
            .await?;
        // What a customer sends or says themselves is not entered by staff.
        let by_staff = [
            SupportSource::Ops,
            SupportSource::Branch,
            SupportSource::Letter,
        ];
        if !by_staff.contains(&request.source) {
            return Err(Fault::invalid("source"));
        }
        // The date of receipt, never a later one than now (SUP-040).
        if request.received_at > self.clock.now() {
            return Err(Fault::invalid("receivedAt"));
        }
        let owner = party.to_string();
        if let Some(movement) = request.movement_id {
            match self.ports.owns_movement(&owner, movement).await {
                Some(true) => {}
                Some(false) => return Err(Fault::not_found()),
                None => return Err(Fault::unanswered()),
            }
        }
        let text = note_text(&request.description);
        self.staff_text(text).await?;
        let entry = Entry {
            owner,
            party,
            by: staff.to_string(),
            source: request.source,
            category: &request.category,
            movement: request.movement_id,
            text: text.to_owned(),
            confirmation: None,
            received: request.received_at,
        };
        let (id, ..) = self.enter(tx, &settings, entry).await?;
        let complaint = self.view_of_case(tx, case_row(id)).await?;
        let answer = RegisterComplaintResponse { complaint };
        once.keep_about(&self.keys, tx, case_row(id), &answer)
            .await?;
        Ok(answer)
    }

    /// A text of staff that the words of any language of the institution would refuse is not
    /// taken (SUP-084). Where they are not known, nothing is taken.
    pub(crate) async fn staff_text(&self, text: &str) -> Result<(), Fault> {
        let languages = self.ports.languages().await;
        let languages = languages.filter(|l| !l.is_empty());
        for language in languages.ok_or_else(Fault::unanswered)? {
            let words = self.words(language.as_str()).await?;
            if refused(text, words.as_ref()) {
                return Err(SupportError::SecretInText.into());
            }
        }
        Ok(())
    }

    pub(crate) async fn withdraw_complaint_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::WithdrawComplaint>,
        request: WithdrawComplaintRequest,
    ) -> Result<WithdrawComplaintResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let principal = admitted.principal();
        let id = request.complaint_id;
        let row = self.own_case(tx, principal, id).await?;
        let by = principal.name();
        if tx.run::<WithdrawCase>((row.id, &by)).await? == 0 {
            return Err(changed());
        }
        tx.run::<QueueCase>((&[row.id], "withdraw", "normal", "withdrawn", None))
            .await?;
        let complaint = self.view_of_case(tx, row.id).await?;
        let answer = WithdrawComplaintResponse { complaint };
        once.keep_about(&self.keys, tx, row.id, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn answer_question_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AnswerQuestion>,
        request: AnswerQuestionRequest,
    ) -> Result<AnswerQuestionResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let principal = admitted.principal();
        let id = request.complaint_id;
        let row = self.own_case(tx, principal, id).await?;
        if tx.run::<ReplyCase>((row.id, &principal.name())).await? == 0 {
            return Err(changed());
        }
        let text = masked(note_text(&request.text), None);
        self.add_statement(tx, row.id, "customer", "reply", &text, None)
            .await?;
        let complaint = self.view_of_case(tx, row.id).await?;
        let answer = AnswerQuestionResponse { complaint };
        once.keep_about(&self.keys, tx, row.id, &answer).await?;
        Ok(answer)
    }

    /// Adds words to a case, sealed for their own row.
    pub(crate) async fn add_statement(
        &self,
        tx: &mut Tx<'_>,
        case: RowId,
        side: &'static str,
        kind: &'static str,
        text: &str,
        authority: Option<&str>,
    ) -> Result<RowId, Fault> {
        let id = self.new_row();
        let body = self.keys.seal(id, text.as_bytes())?;
        let at = At(self.clock.now());
        let params = (id, case, side, kind, &*body, authority, at);
        tx.run::<AddStatement>(params).await?;
        Ok(id)
    }

    pub(crate) async fn get_complaint_now(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetComplaint>,
        request: GetComplaintRequest,
    ) -> Result<GetComplaintResponse, Fault> {
        let principal = admitted.principal();
        let id = case_row(request.complaint_id);
        self.boundaries.step_boundary(Boundary::new(
            "support.GetComplaint",
            "get_complaint_now 1",
            Moment::BeforeChange,
        ));
        let (row, answers) = ctx
            .transaction_boxed(kit_db::Cause::operation("support.GetComplaint"), |tx| {
                Box::pin(async move {
                    let row = self.case_of(tx, id).await?;
                    Ok::<_, Fault>((row, self.answers(tx, id).await?))
                })
            })
            .await?;
        if let Some(staff) = principal.staff_id() {
            if self.excluded(staff, &row).await? {
                return Err(Fault::not_found());
            }
            self.not_conflicted(staff, row.party).await?;
        } else if row.owner != owner(principal)?.0 {
            return Err(Fault::not_found());
        }
        let complaint = view(&row, answers)?;
        Ok(GetComplaintResponse { complaint })
    }
}

/// The case is not in the state that the change needs.
pub(crate) fn changed() -> Fault {
    Fault::General(kit_errors::GeneralError::ChangedMeanwhile)
}

/// The team that takes new cases, never the one complained about.
fn team_without<'a>(settings: &'a Settings, about: &About) -> Result<&'a str, Fault> {
    let mut teams = settings.teams.iter().map(|t| t.code.as_str());
    let other = |t: &&str| about.team.as_ref().is_none_or(|a| a.as_str() != *t);
    teams.find(other).ok_or_else(Fault::unanswered)
}

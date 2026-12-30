// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Roles and assignments (STF-020 to STF-027). Each part of this module asks its own lists; a
//! right named by the caller counts for nothing.

use kit_flow::{Boundary, Moment};
use std::sync::Arc;

use kit_contract::{Admitted, Code, Declared};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{CalendarDate, StaffChangeId, StaffId};
use kit_money::{Currency, Money};

use crate::changes::tell;
use crate::common::{
    answer, codes, digest_of, named_subject, number, reference_of, row_of, said, staff_id,
    staff_ids, uuid_text, words,
};
use crate::drafts::{Draft, open_change};
use crate::fault::Fault;
use crate::module::{Core, asking, staff_row, standing, two};
use crate::queries::{
    Act, Assign, Assignment, AssignmentText, EndOneAssignment, KnownRights, ListRolesPage,
    PutRoleNow, Role, RoleFit, RoleText, UnusedRights,
};
use crate::settings::Rules;
use crate::{
    AssignRoleRequest, AssignRoleResponse, EndAssignmentRequest, EndAssignmentResponse,
    ListRolesRequest, ListRolesResponse, Outside, PutRoleRequest, PutRoleResponse, StaffAssignment,
    StaffChangeEffect, StaffChangeKind, StaffError, StaffEvent, StaffRightsChanged, StaffRole,
    StaffScope, StaffUnusedRight, op,
};

/// An assignment as it is stored.
pub(crate) type AssignmentRow = (
    RowId,
    RowId,
    String,
    Vec<String>,
    Vec<String>,
    Option<i64>,
    Option<String>,
    String,
    String,
    bool,
);

pub(crate) fn assignment_view(row: AssignmentRow) -> Result<StaffAssignment, Fault> {
    let (entry, person, role, units, places, step, currency, from, until, ended) = row;
    let amount_step = match (step, currency) {
        (Some(step), Some(currency)) => {
            let currency = Currency::parse(&currency).map_err(|_| Fault::Damaged)?;
            Some(Money::new(currency, step))
        }
        _ => None,
    };
    let date = |text: &str| CalendarDate::parse(text).map_err(|_| Fault::Damaged);
    Ok(StaffAssignment {
        id: uuid_text(entry)?,
        person_id: staff_id(person)?,
        role_code: Code::parse(&role).map_err(|_| Fault::Damaged)?,
        scope: StaffScope {
            units: codes(&units)?,
            places: codes(&places)?,
            amount_step,
        },
        from: date(&from)?,
        until: date(&until)?,
        ended,
    })
}

/// The terms of an assignment as the database takes them.
type TermParams<'a> = (
    RowId,
    &'a str,
    &'a [&'a str],
    &'a [&'a str],
    Option<i64>,
    Option<&'a str>,
    &'a str,
    &'a str,
);

/// What a request says about scope and dates, in the one form that is signed and stored.
struct Terms<'a> {
    units: Vec<&'a str>,
    places: Vec<&'a str>,
    step: Option<i64>,
    currency: Option<String>,
    from: String,
    until: String,
}

impl<'a> Terms<'a> {
    fn of(request: &'a AssignRoleRequest) -> Result<Self, Fault> {
        let scope = &request.scope;
        let step = scope.amount_step.map(Money::minor_units);
        if step.is_some_and(|step| step < 0) {
            return Err(Fault::invalid("amount_step"));
        }
        Ok(Self {
            units: words(&scope.units),
            places: words(&scope.places),
            step,
            currency: scope.amount_step.map(|m| m.currency().code().to_owned()),
            from: request.from.to_string(),
            until: request.until.to_string(),
        })
    }

    fn params<'p>(&'p self, request: &'p AssignRoleRequest) -> TermParams<'p> {
        (
            staff_row(request.person_id),
            request.role_code.as_str(),
            self.units.as_slice(),
            self.places.as_slice(),
            self.step,
            self.currency.as_deref(),
            self.from.as_str(),
            self.until.as_str(),
        )
    }
}

async fn rights_changed(
    tx: &mut Tx<'_>,
    (person, role): (Option<StaffId>, Code),
    content: &[u8],
) -> Result<(), Fault> {
    let subject = person.map_or_else(
        || named_subject("role", role.as_str()),
        |person| person.to_string(),
    );
    let event = StaffEvent::RightsChanged(StaffRightsChanged {
        person_id: person,
        role_code: Some(role),
        digest: digest_of(content)?,
    });
    tell(tx, subject, event).await
}

fn role_code(code: &Code) -> Result<&str, Fault> {
    let text = code.as_str();
    let fits = (2..=40).contains(&text.len())
        && text.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
        && !text.starts_with('_');
    fits.then_some(text).ok_or(Fault::invalid("code"))
}

impl<O: Outside + 'static> Core<O> {
    /// Refuses unless every person of the request holds a right that opens the operation, by
    /// the signed assignments of this module (STF-020, STF-027). Reviews count for one unit
    /// and are checked there.
    pub(crate) async fn permitted<P: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<P>,
    ) -> Result<(), Fault> {
        let rights: Vec<&str> = P::OPERATION.of_staff().collect();
        if rights.is_empty() || rights == ["wallet.staff.review"] {
            return Ok(());
        }
        let (first, second) = asking(admitted)?;
        self.holding(tx, (first, second), &rights).await
    }

    async fn holding(
        &self,
        tx: &mut Tx<'_>,
        (first, second): (StaffId, Option<StaffId>),
        rights: &[&str],
    ) -> Result<(), Fault> {
        // One person or two, never more.
        for person in core::iter::once(first).chain(second) {
            let params = (staff_row(person), rights);
            if tx.optional::<Act>(params).await? != Some((true,)) {
                return Err(StaffError::StaffRightMissing.into());
            }
        }
        Ok(())
    }

    /// A role is proposed first and stands when the change that names exactly it was approved
    /// and has waited (STF-021).
    pub(crate) async fn put_role(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PutRole>,
        request: &PutRoleRequest,
    ) -> Result<PutRoleResponse, Fault> {
        let (first, second) = two(admitted)?;
        let rules = self.rules(tx).await?;
        rules.fresh()?;
        standing(tx, &[first, second], None).await?;
        let code = role_code(&request.code)?;
        let rights = words(&request.rights);
        let known = tx.optional::<KnownRights>((&rights,)).await?;
        let all = i64::try_from(rights.len()).map_err(|_| Fault::invalid("rights"))?;
        if rights.is_empty() || all > 100 || known != Some((all,)) {
            return Err(Fault::invalid("rights"));
        }
        let version = tx.optional::<Role>((code,)).await?.map(|row| row.1);
        let etag = request.etag.as_ref().map(kit_contract::Token::as_str);
        if etag.map(str::to_owned) != version.map(|v| v.to_string()) {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        let text = tx.optional::<RoleText>((code, &rights)).await?;
        let text = said(text)?;
        let reference = reference_of(&text);
        let mut next = version.unwrap_or(0);
        if open_change(tx, "staff.PutRole", &reference)
            .await?
            .is_some()
        {
            self.watch(4)?;
            let params = (code, rights.as_slice(), reference.as_str());
            answer(&said(tx.optional::<PutRoleNow>(params).await?)?)?;
            next = next.saturating_add(1);
            rights_changed(tx, (None, request.code.clone()), text.as_bytes()).await?;
        } else {
            let draft = self.access_draft(admitted, "staff.PutRole", (&reference, &text), None)?;
            self.open_draft(tx, &rules, draft.borrow()).await?;
        }
        Ok(PutRoleResponse {
            role: StaffRole {
                code: request.code.clone(),
                rights: codes(&rights.iter().map(|&r| r.to_owned()).collect::<Vec<_>>())?,
                holder_ids: Vec::new(),
                conflicting_role_codes: Vec::new(),
                unused_rights: Vec::new(),
                etag: number(next)?,
            },
        })
    }

    /// What the database says against this assignment before anybody signs it.
    async fn fits(
        &self,
        tx: &mut Tx<'_>,
        rules: &Rules,
        request: &AssignRoleRequest,
    ) -> Result<(), Fault> {
        let months = i32::try_from(rules.set.assignment_life).map_err(|_| Fault::Damaged)?;
        let (from, until) = (request.from.to_string(), request.until.to_string());
        let params = (
            staff_row(request.person_id),
            from.as_str(),
            until.as_str(),
            months,
            request.role_code.as_str(),
        );
        let found = tx.optional::<RoleFit>(params).await?;
        let (conflict, group, dates) = found.ok_or(Fault::General(GeneralError::NotFound))?;
        if conflict {
            return Err(StaffError::RightsInConflict.into());
        }
        if !group {
            return Err(StaffError::GroupsSeparated.into());
        }
        if !dates {
            return Err(Fault::invalid("until"));
        }
        Ok(())
    }

    /// Whether this person may receive this role now: not one of the two who ask, active, and
    /// nothing in the database speaks against it.
    async fn may_receive(
        &self,
        tx: &mut Tx<'_>,
        rules: &Rules,
        request: &AssignRoleRequest,
        (first, second): (StaffId, StaffId),
    ) -> Result<(), Fault> {
        let person = request.person_id;
        if person == first || person == second {
            return Err(StaffError::OwnRecord.into());
        }
        let held = standing(tx, &[first, second], Some(person)).await?;
        if !held
            .iter()
            .any(|h| h.0 == staff_row(person) && h.1 == "active")
        {
            return Err(StaffError::PersonNotActive.into());
        }
        self.fits(tx, rules, request).await
    }

    /// An assignment has the ID of its change. It is proposed first; asked again after two
    /// access administrators have signed, one in the console, and the wait, it stands.
    pub(crate) async fn assign_role(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AssignRole>,
        request: &AssignRoleRequest,
    ) -> Result<AssignRoleResponse, Fault> {
        let (first, second) = two(admitted)?;
        let rules = self.rules(tx).await?;
        rules.fresh()?;
        self.may_receive(tx, &rules, request, (first, second))
            .await?;
        let person = request.person_id;
        let terms = Terms::of(request)?;
        let params = terms.params(request);
        let text = said(tx.optional::<AssignmentText>(params).await?)?;
        let reference = reference_of(&text);
        let entry =
            if let Some((change, ..)) = open_change(tx, "staff.AssignRole", &reference).await? {
                self.assign_now(tx, params, &reference).await?;
                let role = (Some(person), request.role_code.clone());
                rights_changed(tx, role, text.as_bytes()).await?;
                change
            } else {
                let what = (reference.as_str(), text.as_str());
                let draft = self.access_draft(admitted, "staff.AssignRole", what, Some(person))?;
                let change = self.open_draft(tx, &rules, draft.borrow()).await?;
                RowId::new(change.to_bytes())
            };
        Ok(AssignRoleResponse {
            assignment: StaffAssignment {
                id: uuid_text(entry)?,
                person_id: person,
                role_code: request.role_code.clone(),
                scope: request.scope.clone(),
                from: request.from,
                until: request.until,
                ended: false,
            },
        })
    }

    /// Lets the approved change of exactly these terms act.
    async fn assign_now(
        &self,
        tx: &mut Tx<'_>,
        terms: TermParams<'_>,
        reference: &str,
    ) -> Result<(), Fault> {
        self.watch(4)?;
        let (person, role, units, places, step, currency, from, until) = terms;
        let params = (
            person, role, units, places, step, currency, from, until, reference,
        );
        answer(&said(tx.optional::<Assign>(params).await?)?)
    }

    pub(crate) async fn end_assignment(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::EndAssignment>,
        request: &EndAssignmentRequest,
    ) -> Result<EndAssignmentResponse, Fault> {
        let (by, _) = asking(admitted)?;
        standing(tx, &[by], None).await?;
        let row = row_of(&request.assignment_id, "assignment_id")?;
        let params = (row, staff_row(by));
        answer(&said(tx.optional::<EndOneAssignment>(params).await?)?)?;
        let found = tx.optional::<Assignment>((row,)).await?;
        let assignment = assignment_view(found.ok_or(Fault::Damaged)?)?;
        let role = (Some(assignment.person_id), assignment.role_code.clone());
        let text = format!("ended\n{}", request.assignment_id);
        rights_changed(tx, role, text.as_bytes()).await?;
        Ok(EndAssignmentResponse { assignment })
    }

    pub(crate) async fn list_roles(
        self: Arc<Self>,
        ctx: &mut Context,
        admitted: &Admitted<op::ListRoles>,
        request: ListRolesRequest,
    ) -> Result<ListRolesResponse, Fault> {
        let size = i64::from(request.page_size.unwrap_or(50).clamp(1, 100));
        let after = request.page_token.map(|t| t.as_str().to_owned());
        let after = after.unwrap_or_default();
        let (who, _) = asking(admitted)?;
        let core = Arc::clone(&self);
        self.boundaries.step_boundary(Boundary::new(
            "staff.rights",
            "list_roles 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("staff.ListRoles"), move |tx| {
            let (core, after) = (Arc::clone(&core), after.clone());
            Box::pin(async move {
                core.reader::<op::ListRoles>(tx, who).await?;
                core.roles(tx, &after, size).await
            })
        })
        .await
    }

    /// A read of the directory: the settings are read, the person stands and holds the right.
    pub(crate) async fn reader<P: Declared>(
        &self,
        tx: &mut Tx<'_>,
        who: StaffId,
    ) -> Result<(), Fault> {
        self.rules(tx).await?;
        let rights: Vec<&str> = P::OPERATION.of_staff().collect();
        self.holding(tx, (who, None), &rights).await?;
        standing(tx, &[who], None).await?;
        Ok(())
    }

    async fn roles(
        &self,
        tx: &mut Tx<'_>,
        after: &str,
        size: i64,
    ) -> Result<ListRolesResponse, Fault> {
        let params = (after, size.saturating_add(1));
        let mut rows = tx.all::<ListRolesPage>(params).await?;
        let next = crate::persons::next_page(&mut rows, size, |row| Ok(row.0.clone()))?;
        let shown: Vec<&str> = rows.iter().map(|row| row.0.as_str()).collect();
        let unused = tx.all::<UnusedRights>((&shown,)).await?;
        let mut roles = Vec::new();
        for (code, rights, version, holders, conflicting) in &rows {
            let unused = unused.iter().filter(|row| row.0 == *code);
            let unused = unused.map(|(_, person, right, used)| {
                Ok::<_, Fault>(StaffUnusedRight {
                    person_id: staff_id(*person)?,
                    right: Code::parse(right).map_err(|_| Fault::Damaged)?,
                    last_used_at: Some(used.0),
                })
            });
            roles.push(StaffRole {
                code: Code::parse(code).map_err(|_| Fault::Damaged)?,
                rights: codes(rights)?,
                holder_ids: staff_ids(holders)?,
                conflicting_role_codes: codes(conflicting)?,
                unused_rights: unused.collect::<Result<_, _>>()?,
                etag: number(*version)?,
            });
        }
        Ok(ListRolesResponse {
            roles,
            next_page_token: next,
            as_of: self.clock.now(),
        })
    }

    /// A draft of this module: a change of who may do what always loosens, class S4.
    pub(crate) fn access_draft<P: Declared>(
        &self,
        admitted: &Admitted<P>,
        op: &'static str,
        (reference, text): (&str, &str),
        subject: Option<StaffId>,
    ) -> Result<OwnDraft, Fault> {
        let (by, _) = asking(admitted)?;
        let signed = admitted.evidence().signed();
        let reason = signed.and_then(kit_contract::Signed::reason);
        // Roles, assignments and clients need two signatures and no reason: none is written.
        let reason = reason.cloned();
        Ok(OwnDraft {
            id: StaffChangeId::new(&*self.clock, &*self.random),
            op,
            reference: reference.to_owned(),
            content: text.to_owned(),
            by,
            subject,
            reason: reason.unwrap_or_else(|| kit_contract::PersonalText::new(String::new())),
        })
    }
}

/// A draft of this module with what it owns.
pub(crate) struct OwnDraft {
    pub(crate) id: StaffChangeId,
    pub(crate) op: &'static str,
    pub(crate) reference: String,
    pub(crate) content: String,
    pub(crate) by: StaffId,
    pub(crate) subject: Option<StaffId>,
    pub(crate) reason: kit_contract::PersonalText,
}

impl OwnDraft {
    pub(crate) fn borrow(&self) -> Draft<'_> {
        Draft {
            id: self.id,
            module: "staff",
            kind: StaffChangeKind::Access,
            op: self.op,
            reference: &self.reference,
            content: self.content.as_bytes(),
            effect: StaffChangeEffect::Loosens,
            class: 1,
            money: None,
            to: None,
            by: self.by,
            subject: self.subject,
            reason: &self.reason,
        }
    }
}

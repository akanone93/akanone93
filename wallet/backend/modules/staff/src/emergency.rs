// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Emergency access (STF-040 to STF-042). It names one delivered procedure, one person and one
//! cell, always ends, and gives no right of this wallet system.

use kit_flow::{Boundary, Moment};
use std::sync::Arc;

use kit_contract::{Admitted, Code, Duration};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{CellId, StaffChangeId};

use crate::changes::tell;
use crate::common::{answer, number, row_of, said, staff_id, staff_ids, uuid_of, uuid_text};
use crate::fault::Fault;
use crate::module::{Core, id, staff_row, standing, two};
use crate::persons::next_page;
use crate::queries::{
    AddEmergency, CheckOne, Emergency, EmergencyRow, EmergencySteps, EmergencyText,
    ListEmergenciesPage, MayRequest, StartEmergency,
};
use crate::rights::OwnDraft;
use crate::{
    ApproveEmergencyRequest, ApproveEmergencyResponse, CheckEmergencyRequest,
    CheckEmergencyResponse, ListEmergenciesRequest, ListEmergenciesResponse, Outside,
    RequestEmergencyRequest, RequestEmergencyResponse, StaffCheckResult, StaffEmergency,
    StaffEmergencyStarted, StaffEmergencyStep, StaffError, StaffEvent, op,
};

/// Seconds of a duration of at least 15 minutes and at most the setting.
fn life(asked: Option<&Duration>, most: u32) -> Result<i32, Fault> {
    let seconds = match asked {
        None => Some(most),
        Some(text) => text.as_str().split_once(' ').and_then(|(count, unit)| {
            let each = match unit {
                "s" => 1,
                "min" => 60,
                "h" => 3600,
                _ => return None,
            };
            count.parse::<u32>().ok()?.checked_mul(each)
        }),
    };
    let fits = seconds.filter(|s| (900..=most).contains(s));
    let fits = fits.and_then(|s| i32::try_from(s).ok());
    fits.ok_or(Fault::invalid("life"))
}

/// The place of a reason: apart from that of the reason of the change of the same ID.
fn place(row: RowId) -> Vec<u8> {
    [row.as_bytes().as_slice(), b"emergency reason"].concat()
}

type Step = (RowId, String, String, At);

/// The recorded steps of one access, out of those of a page.
fn steps(all: &[Step], access: RowId) -> Result<Vec<StaffEmergencyStep>, Fault> {
    let code = |word: &str| Code::parse(word).map_err(|_| Fault::Damaged);
    let own = all.iter().filter(|step| step.0 == access);
    own.map(|(_, step, outcome, at)| {
        Ok(StaffEmergencyStep {
            at: at.0,
            step: code(step)?,
            outcome: code(outcome)?,
        })
    })
    .collect()
}

fn view(cell: CellId, reason: &str, row: EmergencyRow) -> Result<StaffEmergency, Fault> {
    let (entry, person, _, procedure, _, approvers, from, until, result, checked, version) = row;
    let code = |word: &str| Code::parse(word).map_err(|_| Fault::Damaged);
    let result = result.map(|word| StaffCheckResult::of(&word).ok_or(Fault::Damaged));
    Ok(StaffEmergency {
        id: uuid_text(entry)?,
        person_id: staff_id(person)?,
        cell_id: cell,
        procedure: code(&procedure)?,
        reason_code: code(reason)?,
        approver_ids: staff_ids(&approvers)?,
        from: from.map(|at| at.0),
        until: until.map(|at| at.0),
        // Filled from the recorded steps; those on a machine stand in its chains.
        steps: Vec::new(),
        check_result: result.transpose()?,
        checked_by: checked.map(staff_id).transpose()?,
        etag: number(version)?,
    })
}

impl<O: Outside + 'static> Core<O> {
    fn shown(&self, row: EmergencyRow, all: &[Step]) -> Result<StaffEmergency, Fault> {
        let cell = id(row.2, CellId::from_bytes)?;
        let reason = self.secrets.open(&place(row.0), &row.4)?;
        let recorded = steps(all, row.0)?;
        let mut shown = view(cell, &reason, row)?;
        shown.steps = recorded;
        Ok(shown)
    }

    async fn emergency(&self, tx: &mut Tx<'_>, row: RowId) -> Result<StaffEmergency, Fault> {
        let found = tx.optional::<Emergency>((row,)).await?;
        let found = found.ok_or(Fault::General(GeneralError::NotFound))?;
        let steps = tx.all::<EmergencySteps>((&[row],)).await?;
        self.shown(found, &steps)
    }

    pub(crate) async fn request_emergency(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RequestEmergency>,
        request: &RequestEmergencyRequest,
    ) -> Result<RequestEmergencyResponse, Fault> {
        let (first, second) = two(admitted)?;
        let rules = self.rules(tx).await?;
        rules.fresh()?;
        let person = request.person_id;
        standing(tx, &[first, second], Some(person)).await?;
        if request.cell_id != self.trust.cell {
            return Err(StaffError::EmergencyNotPossible.into());
        }
        let procedure = request.procedure.as_str();
        let may = tx
            .optional::<MayRequest>((staff_row(person), procedure))
            .await?;
        answer(&said(may)?)?;
        let seconds = life(request.life.as_ref(), rules.set.emergency_life)?;
        let change = StaffChangeId::new(&*self.clock, &*self.random);
        let row = RowId::new(change.to_bytes());
        let cell = RowId::new(request.cell_id.to_bytes());
        let reason = request.reason_code.as_str();
        let mark = self.secrets.mark(row.as_bytes(), reason.as_bytes());
        let sealed = self.secrets.seal(&place(row), reason.as_bytes())?;
        let params = (staff_row(person), cell, procedure, mark.as_slice(), seconds);
        let text = said(tx.optional::<EmergencyText>(params).await?)?;
        let signed = admitted.evidence().signed();
        let written = signed.and_then(kit_contract::Signed::reason);
        let draft = OwnDraft {
            id: change,
            op: "staff.ApproveEmergency",
            reference: uuid_of(row),
            content: text,
            by: first,
            subject: Some(person),
            reason: written.cloned().ok_or(Fault::invalid("reason"))?,
        };
        self.open_draft(tx, &rules, draft.borrow()).await?;
        let params = (
            row,
            staff_row(person),
            staff_row(first),
            cell,
            procedure,
            sealed.as_slice(),
            mark.as_slice(),
            seconds,
        );
        answer(&said(tx.optional::<AddEmergency>(params).await?)?)?;
        Ok(RequestEmergencyResponse {
            emergency: self.emergency(tx, row).await?,
        })
    }

    /// Starts the access, if two approvers have signed it, one of them in the console.
    pub(crate) async fn approve_emergency(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ApproveEmergency>,
        request: &ApproveEmergencyRequest,
    ) -> Result<ApproveEmergencyResponse, Fault> {
        let (first, second) = two(admitted)?;
        self.rules(tx).await?.fresh()?;
        standing(tx, &[first, second], None).await?;
        self.watch(3)?;
        let row = row_of(&request.emergency_id, "emergency_id")?;
        answer(&said(tx.optional::<StartEmergency>((row,)).await?)?)?;
        let emergency = self.emergency(tx, row).await?;
        let event = StaffEvent::EmergencyStarted(StaffEmergencyStarted {
            emergency_id: emergency.id.clone(),
            person_id: emergency.person_id,
            procedure: emergency.procedure.clone(),
        });
        tell(tx, emergency.person_id, event).await?;
        Ok(ApproveEmergencyResponse { emergency })
    }

    pub(crate) async fn check_emergency(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::CheckEmergency>,
        request: &CheckEmergencyRequest,
    ) -> Result<CheckEmergencyResponse, Fault> {
        let (first, second) = two(admitted)?;
        self.rules(tx).await?.fresh()?;
        standing(tx, &[first, second], None).await?;
        let row = row_of(&request.emergency_id, "emergency_id")?;
        let result = request.result.code();
        let params = (row, staff_row(first), staff_row(second), result);
        answer(&said(tx.optional::<CheckOne>(params).await?)?)?;
        Ok(CheckEmergencyResponse {
            emergency: self.emergency(tx, row).await?,
        })
    }

    pub(crate) async fn list_emergencies(
        self: Arc<Self>,
        ctx: &mut Context,
        admitted: &Admitted<op::ListEmergencies>,
        request: ListEmergenciesRequest,
    ) -> Result<ListEmergenciesResponse, Fault> {
        let size = i64::from(request.page_size.unwrap_or(50).clamp(1, 100));
        let after = match &request.page_token {
            Some(token) => StaffChangeId::parse(token.as_str())
                .map_err(|_| Fault::invalid("page_token"))?
                .to_bytes(),
            None => [0; 16],
        };
        let (who, _) = crate::module::asking(admitted)?;
        let core = Arc::clone(&self);
        self.boundaries.step_boundary(Boundary::new(
            "staff.emergency",
            "list_emergencies 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("staff.ListEmergencies"), move |tx| {
            let core = Arc::clone(&core);
            Box::pin(async move {
                core.own_work::<op::ListEmergencies>(tx, who).await?;
                let params = (RowId::new(after), staff_row(who), size.saturating_add(1));
                let mut rows = tx.all::<ListEmergenciesPage>(params).await?;
                let next = next_page(&mut rows, size, |row| {
                    id(row.0, StaffChangeId::from_bytes).map(|entry| entry.to_string())
                })?;
                let shown: Vec<RowId> = rows.iter().map(|row| row.0).collect();
                let steps = tx.all::<EmergencySteps>((&shown,)).await?;
                let found = rows.into_iter().map(|row| core.shown(row, &steps));
                Ok::<_, Fault>(ListEmergenciesResponse {
                    emergencies: found.collect::<Result<_, _>>()?,
                    next_page_token: next,
                    as_of: core.clock.now(),
                })
            })
        })
        .await
    }
}

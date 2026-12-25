// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The abilities of staff that ADR W-0022 gives: each has a right of its own, asks a reason and
//! writes a record that nobody can change.

use kit_contract::{Admitted, Code, Declared, FilePart, Halt, PartContent, Token, Wire};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ComplaintId, DisputeId, StaffId};

use crate::case_view::{CaseRow, state_of};
use crate::complaint::changed;
use crate::dispute_row::{DisputeRow, dispute_row};
use crate::fault::Fault;
use crate::module::SupportModule;
use crate::once::Once;
use crate::ports::Ports;
use crate::queries::{
    AskComplaint, ClaimComplaint, DisputeEvidence, NameConcerned, RecordAbility, ReleasedFile,
    ReleasedPart,
};
use crate::seal::{note_text, reveal};
use crate::upload::to_base64;
use crate::{
    AskComplaintQuestionRequest, AskComplaintQuestionResponse, ClaimComplaintRequest,
    ClaimComplaintResponse, GetDisputeEvidenceRequest, GetDisputeEvidenceResponse,
    NameConcernedStaffRequest, NameConcernedStaffResponse, ReleaseFileRequest, ReleaseFileResponse,
    SupportComplaintState, SupportError, SupportEvidence, SupportMediaType, op,
};

/// Who signed, and why.
pub(crate) struct Signers {
    pub(crate) staff: StaffId,
    second: Option<StaffId>,
    reason: String,
}

impl Signers {
    pub(crate) fn of<O: Declared>(admitted: &Admitted<O>) -> Result<Self, Fault> {
        let signed = admitted.principal().evidence().signed();
        let signed = signed.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
        let reason = signed.reason().map(reveal).filter(|r| !r.trim().is_empty());
        let reason = reason.ok_or_else(|| Fault::invalid("reason"))?;
        Ok(Self {
            staff: signed.staff(),
            second: signed.second(),
            reason: reason.to_owned(),
        })
    }

    /// Both, where two sign; one person is never both.
    pub(crate) fn two(&self) -> Result<StaffId, Fault> {
        self.second
            .filter(|second| *second != self.staff)
            .ok_or(Fault::General(GeneralError::ApprovalRequired))
    }
}

/// The row that an identifier in the form of a UUID names.
fn row_of(id: &kit_contract::UuidText) -> Result<RowId, Fault> {
    let digits = id.as_str().replace('-', "");
    let value = u128::from_str_radix(&digits, 16).map_err(|_| Fault::invalid("attachmentId"))?;
    Ok(RowId::new(value.to_be_bytes()))
}

pub(crate) fn halted(fault: Fault) -> Halt<SupportError> {
    Halt::from(fault)
}

impl<P: Ports> SupportModule<P> {
    /// Refuses a signer who is the party, a declared relative of it, or unknown.
    async fn unconcerned(&self, signers: &Signers, party: RowId) -> Result<(), Fault> {
        self.not_conflicted(signers.staff, party).await?;
        if let Some(second) = signers.second {
            self.not_conflicted(second, party).await?;
        }
        Ok(())
    }

    async fn record(
        &self,
        tx: &mut Tx<'_>,
        ability: &'static str,
        signers: &Signers,
        (subject, party): (RowId, RowId),
    ) -> Result<(), Fault> {
        let id = self.new_row();
        self.record_as(tx, id, ability, signers, (subject, party))
            .await
    }

    /// The row of one request: its repeat is the same act and writes nothing new.
    pub(crate) fn act_row<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        request: &O::Request,
    ) -> Result<RowId, Fault> {
        let key = admitted.key().ok_or_else(|| Fault::invalid("key"))?;
        let caller = admitted.principal().name();
        let text = format!(
            "ability:{caller}:{}:{}:{}",
            O::OPERATION.name,
            key.as_str(),
            request.write()
        );
        let hash = self.keys.hash(&text);
        let bytes = hash.get(..16).and_then(|b| <[u8; 16]>::try_from(b).ok());
        Ok(RowId::new(bytes.ok_or(Fault::Damaged("hash"))?))
    }

    pub(crate) async fn record_as(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
        ability: &'static str,
        signers: &Signers,
        (subject, party): (RowId, RowId),
    ) -> Result<(), Fault> {
        let reason = self.keys.seal(id, signers.reason.as_bytes())?;
        let staff = signers.staff.to_string();
        let second = signers.second.map(|s| s.to_string());
        let params = (
            id,
            ability,
            &*staff,
            second.as_deref(),
            subject,
            party,
            &*reason,
        );
        tx.run::<RecordAbility>(params).await?;
        Ok(())
    }

    /// The complaint, locked, where none of the signers is concerned.
    pub(crate) async fn workable(
        &self,
        tx: &mut Tx<'_>,
        signers: &Signers,
        id: ComplaintId,
    ) -> Result<CaseRow, Fault> {
        let row = self.locked_case(tx, id).await?;
        for staff in [Some(signers.staff), signers.second].into_iter().flatten() {
            if self.excluded(staff, &row).await? {
                return Err(Fault::not_found());
            }
        }
        self.unconcerned(signers, row.party).await?;
        Ok(row)
    }

    /// The parties of a dispute that no signer may be concerned with.
    pub(crate) async fn dispute_parties(
        &self,
        tx: &mut Tx<'_>,
        signers: &Signers,
        id: DisputeId,
    ) -> Result<RowId, Fault> {
        let row: DisputeRow = self.dispute_of(tx, dispute_row(id)).await?;
        let own = RowId::new(row.party()?.to_bytes());
        self.unconcerned(signers, own).await?;
        if let Some(other) = row.other_party()? {
            self.unconcerned(signers, RowId::new(other.to_bytes()))
                .await?;
        }
        Ok(own)
    }

    pub(crate) async fn dispute_evidence_now(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetDisputeEvidence>,
        request: GetDisputeEvidenceRequest,
    ) -> Result<GetDisputeEvidenceResponse, Fault> {
        let signers = Signers::of(admitted)?;
        let (signers, id) = (&signers, request.dispute_id);
        self.boundaries.step_boundary(Boundary::new(
            "support.GetDisputeEvidence",
            "dispute_evidence_now 1",
            Moment::BeforeChange,
        ));
        let rows = ctx
            .transaction_boxed(Cause::operation("support.GetDisputeEvidence"), |tx| {
                Box::pin(async move {
                    let party = self.dispute_parties(tx, signers, id).await?;
                    let subject = (dispute_row(id), party);
                    self.record(tx, "see_evidence", signers, subject).await?;
                    let rows = tx.all::<DisputeEvidence>((dispute_row(id),)).await?;
                    Ok::<_, Fault>(rows)
                })
            })
            .await?;
        let evidence = rows
            .into_iter()
            .map(|(kind, source, at, reference)| {
                let damaged = || Fault::Damaged("evidence");
                Ok(SupportEvidence {
                    kind: Code::parse(&kind).map_err(|_| damaged())?,
                    source: Code::parse(&source).map_err(|_| damaged())?,
                    at: at.0,
                    reference: Token::parse(&reference).map_err(|_| damaged())?,
                })
            })
            .collect::<Result<_, Fault>>()?;
        Ok(GetDisputeEvidenceResponse { evidence })
    }

    pub(crate) async fn claim_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ClaimComplaint>,
        request: ClaimComplaintRequest,
    ) -> Result<ClaimComplaintResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let signers = Signers::of(admitted)?;
        let row = self.workable(tx, &signers, request.complaint_id).await?;
        self.record(tx, "claim_complaint", &signers, (row.id, row.party))
            .await?;
        let staff = signers.staff.to_string();
        if tx.run::<ClaimComplaint>((row.id, &*staff)).await? != 1 {
            return Err(changed());
        }
        let state = self.state_now(tx, request.complaint_id).await?;
        let answer = ClaimComplaintResponse { state };
        once.keep_about(&self.keys, tx, row.id, &answer).await?;
        Ok(answer)
    }

    async fn state_now(
        &self,
        tx: &mut Tx<'_>,
        id: ComplaintId,
    ) -> Result<SupportComplaintState, Fault> {
        state_of(&self.locked_case(tx, id).await?)
    }

    pub(crate) async fn ask_question_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AskComplaintQuestion>,
        request: AskComplaintQuestionRequest,
    ) -> Result<AskComplaintQuestionResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let signers = Signers::of(admitted)?;
        let question = note_text(&request.question);
        self.staff_text(question).await?;
        let row = self.workable(tx, &signers, request.complaint_id).await?;
        self.record(tx, "ask_question", &signers, (row.id, row.party))
            .await?;
        let staff = signers.staff.to_string();
        if tx.run::<AskComplaint>((row.id, &*staff)).await? != 1 {
            return Err(changed());
        }
        self.add_statement(tx, row.id, "institution", "question", question, None)
            .await?;
        let state = self.state_now(tx, request.complaint_id).await?;
        let answer = AskComplaintQuestionResponse { state };
        once.keep_about(&self.keys, tx, row.id, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn name_concerned_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::NameConcernedStaff>,
        request: NameConcernedStaffRequest,
    ) -> Result<NameConcernedStaffResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let signers = Signers::of(admitted)?;
        if signers.staff == request.staff_id {
            return Err(Fault::not_found());
        }
        let row = self.workable(tx, &signers, request.complaint_id).await?;
        self.record(tx, "name_concerned", &signers, (row.id, row.party))
            .await?;
        let (by, about) = (signers.staff.to_string(), request.staff_id.to_string());
        if tx.run::<NameConcerned>((row.id, &*by, &*about)).await? != 1 {
            return Err(changed());
        }
        let state = self.state_now(tx, request.complaint_id).await?;
        let answer = NameConcernedStaffResponse { state };
        once.keep_about(&self.keys, tx, row.id, &answer).await?;
        Ok(answer)
    }

    /// One part of a file that the check has passed, recorded before it leaves.
    async fn released(
        &self,
        tx: &mut Tx<'_>,
        signers: &Signers,
        request: &ReleaseFileRequest,
    ) -> Result<ReleaseFileResponse, Fault> {
        let damaged = || Fault::Damaged("file");
        let file = row_of(&request.attachment_id)?;
        let found = tx.optional::<ReleasedFile>((file,)).await?;
        let (owner, scan, media, count) = found.ok_or_else(Fault::not_found)?;
        self.unconcerned(signers, owner).await?;
        if scan != "clean" {
            return Err(SupportError::FileNotAccepted.into());
        }
        let position = i32::try_from(request.position).map_err(|_| Fault::invalid("position"))?;
        let part = tx.optional::<ReleasedPart>((file, position)).await?;
        let (row, sealed) = part.ok_or_else(Fault::not_found)?;
        self.record(tx, "release_file", signers, (file, owner))
            .await?;
        let content = to_base64(&self.keys.open(row, &sealed)?);
        let media = media.as_deref().and_then(SupportMediaType::of);
        Ok(ReleaseFileResponse {
            part: FilePart {
                position: request.position,
                content: PartContent::parse(&content).map_err(|_| damaged())?,
                head: None,
            },
            parts: u32::try_from(count).map_err(|_| damaged())?,
            media_type: media.ok_or_else(damaged)?,
        })
    }

    pub(crate) async fn release_file_now(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReleaseFile>,
        request: ReleaseFileRequest,
    ) -> Result<ReleaseFileResponse, Fault> {
        let signers = Signers::of(admitted)?;
        let (signers, request) = (&signers, &request);
        self.boundaries.step_boundary(Boundary::new(
            "support.ReleaseFile",
            "release_file_now 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("support.ReleaseFile"), |tx| {
            Box::pin(async move { self.released(tx, signers, request).await })
        })
        .await
    }
}

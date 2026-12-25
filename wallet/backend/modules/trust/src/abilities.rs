// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The ability of staff that ADR W-0022 gives: the sealed note of one fraud report, read with a
//! right of its own and a reason, and recorded each time.

use kit_class::Purpose;
use kit_contract::{Admitted, PersonalNote};
use kit_db::{Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};

use crate::fault::Fault;
use crate::module::{TrustModule, row};
use crate::ports::Ports;
use crate::queries::RecordNoteRead;
use crate::{GetReportNoteRequest, GetReportNoteResponse, op};

impl<P: Ports> TrustModule<P> {
    /// The words of the person, only after the record of this reading is stored.
    pub(crate) async fn report_note(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetReportNote>,
        request: GetReportNoteRequest,
    ) -> Result<GetReportNoteResponse, Fault> {
        let signed = admitted.principal().evidence().signed();
        let signed = signed.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
        let reason = signed.reason().map(|text| text.reveal_for(&NoteCheck));
        let reason = reason.filter(|r| !r.trim().is_empty());
        let reason = reason.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
        // Refuses the party, a receiver and a relative of either, as if there were no report.
        let report = request.report_id;
        let loaded = self.own_report(ctx, admitted.principal(), report).await?;
        let id = row(report.to_bytes());
        let notes = loaded
            .facts
            .iter()
            .filter(|fact| fact.1 == id)
            .map(|fact| {
                let text = self.keys.open(&fact.2, &fact.3);
                let text = text.and_then(|text| PersonalNote::parse(text).ok());
                text.ok_or(Fault::Damaged("note"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut bytes = [0_u8; 16];
        self.random.fill(&mut bytes);
        let read = RowId::new(bytes);
        let staff = signed.staff().to_string();
        let sealed = self.keys.seal(&staff, reason);
        let sealed = sealed.ok_or(Fault::Damaged("reason"))?;
        self.boundaries.step_boundary(Boundary::new(
            "trust.GetReportNote",
            "report_note 1",
            Moment::BeforeChange,
        ));
        let (staff, sealed) = (&staff, &sealed);
        ctx.transaction_boxed(Cause::operation("trust.GetReportNote"), |tx| {
            Box::pin(async move {
                tx.run::<RecordNoteRead>((read, staff, id, sealed)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(GetReportNoteResponse { notes })
    }
}

/// Why the reason of the staff member is read: to keep it, sealed, with the record.
struct NoteCheck;

impl Purpose for NoteCheck {
    fn name(&self) -> &'static str {
        "trust_note_record"
    }
}

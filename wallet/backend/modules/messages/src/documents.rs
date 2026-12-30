// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Signed documents: a file goes out only as it was when the message was made.

use kit_contract::{Admitted, Token};
use kit_db::{At, Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};

use crate::fault::Fault;
use crate::inbox::digest;
use crate::ports::FileFacts;
use crate::queries::Document;
use crate::{GetDocumentRequest, GetDocumentResponse, MessageError, MessageModule, op};

/// Documents of one message.
pub(crate) const MOST: usize = 10;

impl MessageModule {
    /// The facts of every document of a request; each must exist and be a signed PDF.
    pub(crate) async fn files(&self, references: &[Token]) -> Result<Vec<FileFacts>, Fault> {
        if references.len() > MOST {
            return Err(Fault::General(GeneralError::InvalidRequest {
                field: "document_refs",
            }));
        }
        let mut found = Vec::new();
        for reference in references {
            let store = self.documents.as_ref();
            let store = store.ok_or(MessageError::DocumentUnavailable)?;
            let facts = store.facts(reference.as_str()).await;
            let facts = facts.filter(|facts| facts.signed);
            found.push(facts.ok_or(MessageError::DocumentUnavailable)?);
        }
        Ok(found)
    }

    /// Staff open any document, with permission and reason; a person only an own one.
    pub(crate) async fn document(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetDocument>,
        request: &GetDocumentRequest,
    ) -> Result<GetDocumentResponse, Fault> {
        let not_found = || Fault::General(GeneralError::NotFound);
        let owner = if admitted.principal().staff_id().is_some() {
            None
        } else {
            let party = admitted.principal().party().ok_or_else(not_found)?;
            Some(RowId::new(party.to_bytes()))
        };
        let id = RowId::new(request.message_id.to_bytes());
        let reference = request.document_ref.as_str();
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move {
                    let found = tx.optional::<Document>((id, reference, owner)).await?;
                    Ok::<_, Fault>(found)
                })
            })
            .await?;
        let (hash, At(valid_from), until) = found.ok_or_else(not_found)?;
        let stored = digest(&hash)?;
        let store = self.documents.as_ref();
        let store = store.ok_or(MessageError::DocumentUnavailable)?;
        let facts = store.facts(reference).await;
        let sound = facts.is_some_and(|facts| facts.signed && facts.hash == stored);
        let address = if sound {
            store.link(reference).await
        } else {
            None
        };
        let Some(address) = address else {
            let what = request.message_id.to_string();
            let boundary = Boundary::new("message.Document", "store", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            ctx.transaction_boxed(Cause::operation("message.Send"), |tx| {
                let what = &what;
                Box::pin(async move {
                    crate::intake::alert(tx, "document", what, "document_unavailable").await
                })
            })
            .await?;
            return Err(MessageError::DocumentUnavailable.into());
        };
        Ok(GetDocumentResponse {
            address,
            document_hash: stored,
            valid_from,
            valid_until: until.map(|at| at.0),
        })
    }
}

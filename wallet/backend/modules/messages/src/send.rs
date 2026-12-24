// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `message.Send`: a module asks for a message by its key.

use kit_contract::{Admitted, Declared, Wire};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_ids::Instant;

use crate::fault::Fault;
use crate::intake::{Made, Wish};
use crate::{MessageError, MessageModule, SendRequest, SendResponse, op};

const fn invalid(field: &'static str) -> Fault {
    Fault::General(GeneralError::InvalidRequest { field })
}

impl MessageModule {
    pub(crate) async fn asked(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Send>,
        request: &SendRequest,
    ) -> Result<SendResponse, Fault> {
        let key = admitted.key().ok_or_else(|| invalid("key"))?;
        let module = admitted.principal().calling_module();
        let module = module.ok_or(Fault::General(GeneralError::NotAllowed))?;
        if request.number.is_some() || request.code.is_some() {
            return Err(Fault::General(GeneralError::FeatureDisabled));
        }
        if !request.document_refs.is_empty() {
            // Documents are built later; a message must not silently lose one.
            return Err(invalid("document_refs"));
        }
        let rule = self
            .book
            .rule_of(request.template_key.as_str())
            .ok_or(MessageError::TemplateUnknown)?;
        if !rule.senders.iter().any(|sender| sender == module.name()) {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        let party = request.party_id.ok_or_else(|| invalid("party_id"))?;
        let origin = format!("{}:{}:{key}", op::Send::OPERATION.name, module.name());
        let content = self.keys.hash("send", &[&request.write().to_string()]);
        let subject = request.subject_ref.as_ref().map_or("", |s| s.as_str());
        let now: Instant = self.clock.now();
        let wish = Wish {
            origin,
            content,
            party,
            subject,
            happened: now.unix_millis(),
            values: &request.values,
        };
        match self.make(ctx, &rule, wish).await? {
            Made::Message(id) => Ok(SendResponse {
                message_id: Some(id),
            }),
            Made::Withheld(fault) => Err(fault),
        }
    }
}

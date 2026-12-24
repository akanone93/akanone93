// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A stored conversation as the interface shows it.

use kit_contract::{Code, Token, Wire};
use kit_ids::{ConversationId, PartyId};

use crate::fault::Fault;
use crate::queries::ConversationRow;
use crate::{SupportChannel, SupportContext, SupportConversation, SupportConversationState};

pub(crate) fn state_of(code: &str) -> Result<SupportConversationState, Fault> {
    SupportConversationState::of(code).ok_or(Fault::Damaged("state"))
}

/// A stored conversation; the assignee is told to staff only.
pub(crate) fn view(row: &ConversationRow, for_staff: bool) -> Result<SupportConversation, Fault> {
    let (id, _, party, state, channel, language, team, assignee, context, at, etag, _, _) = row;
    let damaged = || Fault::Damaged("conversation");
    let id = ConversationId::from_bytes(*id.as_bytes()).map_err(|_| damaged())?;
    let context = serde_json::from_str(context).map_err(|_| damaged())?;
    let context = SupportContext::accept(context).map_err(|_| damaged())?;
    let empty = context == SupportContext::default_empty();
    let assignee = assignee.as_deref().filter(|_| for_staff);
    Ok(SupportConversation {
        conversation_id: id,
        party_id: PartyId::from_bytes(*party.as_bytes()).map_err(|_| damaged())?,
        state: state_of(state)?,
        channel: SupportChannel::of(channel).ok_or_else(damaged)?,
        language: kit_contract::Language::parse(language).map_err(|_| damaged())?,
        team: Some(Code::parse(team).map_err(|_| damaged())?),
        assignee: assignee
            .map(|a| kit_ids::StaffId::parse(a).map_err(|_| damaged()))
            .transpose()?,
        context: (!empty).then_some(context),
        created_at: at.0,
        etag: Token::parse(&etag.to_string()).map_err(|_| damaged())?,
    })
}

impl SupportContext {
    pub(crate) fn default_empty() -> Self {
        Self {
            page: None,
            movement_id: None,
            card_id: None,
            error_code: None,
        }
    }
}

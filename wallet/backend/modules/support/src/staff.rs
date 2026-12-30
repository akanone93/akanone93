// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Conversations of staff (SUP-016 to SUP-018): the own team or an open customer view, never
//! the own case; claim, answer and hand over.

use kit_contract::Admitted;
use kit_db::{Context, RowId, Tx};
use kit_ids::{PartyId, StaffId};

use crate::convo::{Written, note, row_of, seconds};
use crate::fault::Fault;
use crate::once::Once;
use crate::queries::{
    Claim, ConversationRow, HandOverTo, Handovers, InsertHandover, ListParty, ListStaff,
};
use crate::seal::note_text;
use crate::secrets::refused;
use crate::tell::replied;
use crate::view::view;
use crate::{
    HandOverRequest, HandOverResponse, Ports, ReplyConversationRequest, ReplyConversationResponse,
    StaffView, SupportAuthor, SupportError, SupportModule, SupportStatement, op,
};

impl<P: Ports> SupportModule<P> {
    async fn view_of(&self, staff: StaffId) -> Result<StaffView, Fault> {
        let view = self.ports.staff_view(staff).await;
        view.ok_or_else(Fault::unanswered)
    }

    /// Only a clear "no" lets staff near a conversation of this party.
    pub(crate) async fn not_conflicted(&self, staff: StaffId, party: RowId) -> Result<(), Fault> {
        let party = PartyId::from_bytes(*party.as_bytes()).map_err(|_| Fault::Damaged("party"))?;
        match self.ports.conflicted(staff, party).await {
            Some(false) => Ok(()),
            Some(true) => Err(Fault::not_found()),
            None => Err(Fault::unanswered()),
        }
    }

    /// Reading: the own team, or an open view of the customer.
    pub(crate) async fn may_see(&self, staff: StaffId, row: &ConversationRow) -> Result<(), Fault> {
        let view = self.view_of(staff).await?;
        let own = view.teams.iter().any(|t| t.as_str() == row.6);
        let open = view.views.iter().any(|p| p.to_bytes() == *row.2.as_bytes());
        if !own && !open {
            return Err(Fault::not_found());
        }
        self.not_conflicted(staff, row.2).await
    }

    /// Writing: the own team only.
    pub(crate) async fn may_work(
        &self,
        staff: StaffId,
        row: &ConversationRow,
    ) -> Result<(), Fault> {
        let view = self.view_of(staff).await?;
        if !view.teams.iter().any(|t| t.as_str() == row.6) {
            return Err(Fault::not_found());
        }
        self.not_conflicted(staff, row.2).await
    }

    pub(crate) async fn staff_list(
        &self,
        ctx: &mut Context,
        staff: StaffId,
        party: Option<PartyId>,
        state: Option<&'static str>,
        before: RowId,
    ) -> Result<Vec<(RowId,)>, Fault> {
        let view = self.view_of(staff).await?;
        if let Some(party) = party {
            if !view.views.contains(&party) {
                return Err(Fault::not_found());
            }
            // As for one conversation: not even a page token where staff may not look.
            self.not_conflicted(staff, RowId::new(party.to_bytes()))
                .await?;
            let party = RowId::new(party.to_bytes());
            return ctx
                .read_boxed(|rx| {
                    Box::pin(async move {
                        Ok::<_, Fault>(rx.all::<ListParty>((party, state, before)).await?)
                    })
                })
                .await;
        }
        let teams: Vec<String> = view.teams.iter().map(|t| t.as_str().to_owned()).collect();
        ctx.read_boxed(|rx| {
            let teams = teams.clone();
            Box::pin(async move {
                let teams: Vec<&str> = teams.iter().map(String::as_str).collect();
                Ok::<_, Fault>(rx.all::<ListStaff>((&teams, state, before)).await?)
            })
        })
        .await
    }

    pub(crate) async fn reply_conversation_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ReplyConversation>,
        request: ReplyConversationRequest,
    ) -> Result<ReplyConversationResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let settings = self.settings().await?;
        let staff = admitted
            .principal()
            .staff_id()
            .ok_or_else(Fault::not_found)?;
        let id = request.conversation_id;
        let row = self.locked(tx, id, None, &settings).await?;
        self.may_work(staff, &row).await?;
        let text = request.text.as_ref().map(note_text);
        let known = self.words(&row.5).await?;
        if text.is_some_and(|t| refused(t, known.as_ref())) {
            return Err(SupportError::SecretInText.into());
        }
        let etag = version(request.etag.as_str())?;
        let by = staff.to_string();
        let idle = seconds(settings.claim_idle);
        if tx.run::<Claim>((row_of(id), etag, &by, idle)).await? == 0 {
            return Err(stale(&row));
        }
        let message = match text {
            Some(text) => {
                let written = Written {
                    author: SupportAuthor::Staff,
                    text: Some(text),
                    file: None,
                };
                let message = self.append(tx, &settings, row_of(id), written).await?;
                replied(tx, id, row.2).await?;
                Some(message)
            }
            None => None,
        };
        let row = self.locked(tx, id, None, &settings).await?;
        let answer = ReplyConversationResponse {
            conversation: view(&row, true)?,
            message,
        };
        once.keep_about(&self.keys, tx, row_of(id), &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn hand_over_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::HandOver>,
        request: HandOverRequest,
    ) -> Result<HandOverResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let settings = self.settings().await?;
        let staff = admitted
            .principal()
            .staff_id()
            .ok_or_else(Fault::not_found)?;
        let id = request.conversation_id;
        let row = self.locked(tx, id, None, &settings).await?;
        self.may_work(staff, &row).await?;
        let words = note_text(&request.note);
        if refused(words, self.words(&row.5).await?.as_ref()) {
            return Err(SupportError::SecretInText.into());
        }
        let to = request.team.as_str();
        if to == row.6 || !settings.teams.iter().any(|t| t.code == request.team) {
            return Err(Fault::invalid("team"));
        }
        let etag = version(request.etag.as_str())?;
        let by = staff.to_string();
        let idle = seconds(settings.claim_idle);
        let params = (row_of(id), etag, to, &*by, idle);
        if tx.run::<HandOverTo>(params).await? == 0 {
            return Err(stale(&row));
        }
        let note_row = self.new_row();
        let sealed = self.keys.seal(note_row, words.as_bytes())?;
        let params = (note_row, row_of(id), &*row.6, to, &*by, &*sealed);
        tx.run::<InsertHandover>(params).await?;
        let row = self.locked(tx, id, None, &settings).await?;
        let answer = HandOverResponse {
            conversation: view(&row, true)?,
        };
        once.keep_about(&self.keys, tx, row_of(id), &answer).await?;
        Ok(answer)
    }

    /// The notes of hand-overs, newest first.
    pub(crate) async fn notes(
        &self,
        ctx: &mut Context,
        conversation: RowId,
    ) -> Result<Vec<SupportStatement>, Fault> {
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<Handovers>((conversation,)).await?) })
            })
            .await?;
        rows.into_iter()
            .map(|(row, team, sealed, at)| {
                Ok(SupportStatement {
                    side: kit_contract::Code::parse(&team).map_err(|_| Fault::Damaged("team"))?,
                    text: note(&self.keys.open_text(row, &sealed)?)?,
                    created_at: at.0,
                })
            })
            .collect()
    }
}

fn version(etag: &str) -> Result<i64, Fault> {
    etag.parse().map_err(|_| Fault::invalid("etag"))
}

/// Why a change of staff found no row: the conversation is over, or somebody was faster.
fn stale(row: &ConversationRow) -> Fault {
    if matches!(row.3.as_str(), "solved" | "closed") {
        Fault::invalid("conversation_id")
    } else {
        Fault::General(kit_errors::GeneralError::ChangedMeanwhile)
    }
}

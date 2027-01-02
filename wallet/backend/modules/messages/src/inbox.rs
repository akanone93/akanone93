// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The inbox of a person: list, count, search, reading and the secure letter. Every read and
//! change is bound to the party of the session; a message of somebody else does not exist.

use kit_contract::{Admitted, Code, EntityRef, Hash, Language, Token};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{MessageId, PartyId};

use crate::fault::Fault;
use crate::prefs::owner;
use crate::queries::{
    ConfirmRead, EntryOf, EntryRow, Erase, Inbox, Letter, LetterRow, MarkRead, Retire, Unread,
};
use crate::{
    ConfirmReadRequest, ConfirmReadResponse, GetMessageRequest, GetMessageResponse,
    ListInboxRequest, ListInboxResponse, MarkReadRequest, MarkReadResponse, MessageCategory,
    MessageChannel, MessageEntry, MessageError, MessageEvent, MessageLetter, MessageModule,
    MessageRead, MessageState, MessageTopic, op,
};

/// Messages of one page, and of one search.
const PAGE: u32 = 30;
const PAGE_MOST: u32 = 100;
const SEARCHED: u32 = 500;

const fn invalid(field: &'static str) -> Fault {
    Fault::General(GeneralError::InvalidRequest { field })
}

/// The row that no message reaches: the first page begins below it.
pub(crate) const TOP: RowId = RowId::new([0xff; 16]);

pub(crate) fn cursor(token: Option<&Token>) -> Result<RowId, Fault> {
    let Some(token) = token else { return Ok(TOP) };
    let id = MessageId::parse(token.as_str()).map_err(|_| invalid("page_token"))?;
    Ok(RowId::new(id.to_bytes()))
}

pub(crate) fn message_id(row: RowId) -> Result<MessageId, Fault> {
    MessageId::from_bytes(*row.as_bytes()).map_err(|_| Fault::Damaged("id"))
}

pub(crate) fn next_page(last: RowId) -> Result<Token, Fault> {
    let id = message_id(last)?.to_string();
    Token::parse(&id).map_err(|_| Fault::Damaged("token"))
}

fn letter_of(row: LetterRow) -> Result<MessageLetter, Fault> {
    let (reference, hash, from, until, opened, confirmed) = row;
    Ok(MessageLetter {
        document_ref: Token::parse(&reference).map_err(|_| Fault::Damaged("document"))?,
        document_hash: digest(&hash)?,
        valid_from: from.0,
        valid_until: until.map(|at| at.0),
        opened_at: opened.map(|at| at.0),
        confirmed_at: confirmed.map(|at| at.0),
    })
}

pub(crate) fn digest(bytes: &[u8]) -> Result<Hash, Fault> {
    let hex = crate::content::hex(bytes);
    Hash::parse(&hex).map_err(|_| Fault::Damaged("hash"))
}

impl MessageModule {
    pub(crate) fn entry(&self, row: EntryRow) -> Result<MessageEntry, Fault> {
        let (
            id,
            subject,
            key,
            release,
            topic,
            category,
            language,
            sealed,
            state,
            created,
            expires,
            read,
            documents,
        ) = row;
        let damaged = || Fault::Damaged("message");
        let state = if read.is_some() {
            Some(MessageState::Read)
        } else {
            MessageState::of(&state)
        };
        let documents = documents.iter().map(|r| Token::parse(r));
        Ok(MessageEntry {
            id: message_id(id)?,
            subject_ref: EntityRef::parse(&subject).ok(),
            template_key: Code::parse(&key).map_err(|_| damaged())?,
            release: Hash::parse(&release).map_err(|_| damaged())?,
            topic: MessageTopic::of(&topic).ok_or_else(damaged)?,
            category: MessageCategory::of(&category).ok_or_else(damaged)?,
            language: Language::parse(&language).map_err(|_| damaged())?,
            values: self.keys.open(id, &sealed)?,
            document_refs: documents.collect::<Result<_, _>>().map_err(|_| damaged())?,
            state: state.ok_or_else(damaged)?,
            created_at: created.0,
            expires_at: expires.0,
            read_at: read.map(|at| at.0),
        })
    }

    /// Whether the text that the person reads holds what is searched for.
    async fn holds(&self, entry: &MessageEntry, party: PartyId, wanted: &str) -> bool {
        let Some(rule) = self.book.rule_of(entry.template_key.as_str()) else {
            return false;
        };
        let release = entry.release.to_string();
        let order = crate::texts::Order {
            rule: &rule,
            release: &release,
            language: &entry.language,
            channel: MessageChannel::Inbox,
            values: &entry.values,
            own: Some(party),
            detail: false,
            code: None,
        };
        let text = self.compose(&order).await;
        text.is_ok_and(|text| text.to_lowercase().contains(wanted))
    }

    pub(crate) async fn inbox(
        &self,
        ctx: &mut Context,
        party: Option<PartyId>,
        request: &ListInboxRequest,
    ) -> Result<ListInboxResponse, Fault> {
        let (party, id) = owner(party)?;
        let size = request.page_size.unwrap_or(PAGE).clamp(1, PAGE_MOST);
        let wanted = request.search.as_ref().map(crate::seal::text);
        let wanted = wanted.map(|text| text.to_lowercase());
        let read = if wanted.is_some() { SEARCHED } else { size };
        let below = cursor(request.page_token.as_ref())?;
        let category = request.category.map(MessageCategory::code);
        let limit = i64::from(read);
        let (rows, unread) = ctx
            .read_boxed(|tx| {
                Box::pin(async move {
                    let rows = tx.all::<Inbox>((id, below, category, limit)).await?;
                    let unread = tx.optional::<Unread>((id,)).await?;
                    Ok::<_, Fault>((rows, unread))
                })
            })
            .await?;
        let full = rows.len() == usize::try_from(read).unwrap_or(usize::MAX);
        let mut messages = Vec::new();
        let mut last = None;
        let mut more = full;
        for row in rows {
            if messages.len() == usize::try_from(size).unwrap_or(usize::MAX) {
                more = true;
                break;
            }
            last = Some(row.0);
            let entry = self.entry(row)?;
            match &wanted {
                Some(wanted) if !self.holds(&entry, party, wanted).await => {}
                _ => messages.push(entry),
            }
        }
        let next_page_token = last.filter(|_| more).map(next_page).transpose()?;
        Ok(ListInboxResponse {
            messages,
            unread_count: unread.map_or(0, |(count,)| count.unsigned_abs()),
            next_page_token,
            as_of: self.clock.now(),
        })
    }

    pub(crate) async fn one(
        &self,
        ctx: &mut Context,
        party: Option<PartyId>,
        request: &GetMessageRequest,
    ) -> Result<GetMessageResponse, Fault> {
        let (_, owner) = owner(party)?;
        let id = RowId::new(request.message_id.to_bytes());
        let (row, letter) = ctx
            .read_boxed(|tx| {
                Box::pin(async move {
                    let row = tx.optional::<EntryOf>((owner, id)).await?;
                    let letter = tx.optional::<Letter>((id,)).await?;
                    Ok::<_, Fault>((row, letter))
                })
            })
            .await?;
        let row = row.ok_or(Fault::General(GeneralError::NotFound))?;
        Ok(GetMessageResponse {
            message: self.entry(row)?,
            letter: letter.map(letter_of).transpose()?,
        })
    }

    pub(crate) async fn read_marked(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::MarkRead>,
        request: &MarkReadRequest,
    ) -> Result<MarkReadResponse, Fault> {
        let (party, id) = owner(admitted.principal().party())?;
        if request.message_ids.is_empty() || request.message_ids.len() > 100 {
            return Err(invalid("message_ids"));
        }
        let ids: Vec<RowId> = request
            .message_ids
            .iter()
            .map(|id| RowId::new(id.to_bytes()))
            .collect();
        let device = admitted.principal().device();
        let device = device.map(|device| RowId::new(device.id.to_bytes()));
        let done = tx.optional::<MarkRead>((id, &ids[..], device)).await?;
        let new = done.and_then(|(new,)| new);
        for row in new.ok_or(Fault::General(GeneralError::NotFound))? {
            self.tell_read(tx, message_id(row)?, party).await?;
        }
        let unread = tx.optional::<Unread>((id,)).await?;
        Ok(MarkReadResponse {
            unread_count: unread.map_or(0, |(count,)| count.unsigned_abs()),
        })
    }

    async fn tell_read(
        &self,
        tx: &mut Tx<'_>,
        message_id: MessageId,
        party_id: PartyId,
    ) -> Result<(), Fault> {
        let event = MessageEvent::Read(MessageRead {
            message_id,
            party_id,
            read_at: self.clock.now(),
        });
        kit_events::write(tx, message_id, &event).await?;
        Ok(())
    }

    pub(crate) async fn confirmed(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ConfirmRead>,
        request: &ConfirmReadRequest,
    ) -> Result<ConfirmReadResponse, Fault> {
        let (party, owner) = owner(admitted.principal().party())?;
        let id = RowId::new(request.message_id.to_bytes());
        let device = admitted.principal().device();
        let device = device.map(|device| RowId::new(device.id.to_bytes()));
        let unread = tx.optional::<Unread>((owner,)).await?;
        let done = tx.optional::<ConfirmRead>((owner, id, device)).await?;
        if done != Some((true,)) {
            return Err(Fault::General(GeneralError::NotFound));
        }
        if tx.optional::<Unread>((owner,)).await? != unread {
            self.tell_read(tx, request.message_id, party).await?;
        }
        let letter = tx.optional::<Letter>((id,)).await?;
        let letter = letter.ok_or(MessageError::DocumentUnavailable)?;
        Ok(ConfirmReadResponse {
            letter: letter_of(letter)?,
        })
    }

    /// After the erasure of a party (`MSG-051`): values and addresses go, the proof stays.
    ///
    /// # Errors
    /// A database error.
    pub async fn erase_party(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<(), kit_contract::Refusal<MessageError>> {
        let id = RowId::new(party.to_bytes());
        let boundary = Boundary::new("message.EraseParty", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("message.Send"), |tx| {
            Box::pin(async move {
                tx.optional::<Erase>((id,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(())
    }

    /// Removes the content of messages that are older than `consent.retention` says; without
    /// that setting everything is kept. Returns how many went.
    ///
    /// # Errors
    /// A database error.
    pub async fn remove_old(
        &self,
        ctx: &mut Context,
    ) -> Result<u64, kit_contract::Refusal<MessageError>> {
        let Some(retention) = self.book.timing().retention else {
            return Ok(0);
        };
        let seconds = i64::try_from(retention.as_secs()).unwrap_or(i64::MAX);
        let boundary = Boundary::new("message.RemoveOld", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let removed = ctx
            .transaction_boxed(Cause::operation("message.Send"), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.run::<Retire>((seconds,)).await?) })
            })
            .await?;
        Ok(removed)
    }
}

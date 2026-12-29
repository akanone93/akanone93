// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Conversations of the people who are helped (SUP-010 to SUP-013).

use core::time::Duration;

use kit_contract::{
    Admitted, Declared, Language, PersonalNote, PersonalText, Principal, Token, UuidText, Wire,
};
use kit_db::{Context, RowId, Rx, Tx};
use kit_ids::{ConversationId, PartyId};

use crate::fault::Fault;
use crate::once::Once;
use crate::queries::{
    ConversationOf, ConversationRow, Conversations, InsertMessage, JoinAssistant, LeaveAssistant,
    ListOwn, LockConversation, MessageRow, Messages, NotHelped, QueueClosed, QueueDesk, Solve,
    Start, WaitMedian, WriteTurn,
};
use crate::seal::note_text;
use crate::secrets::{SecretWords, masked};
use crate::view::{state_of, view};
use crate::{
    GetConversationRequest, GetConversationResponse, ListConversationsRequest,
    ListConversationsResponse, Ports, SendMessageRequest, SendMessageResponse, Settings,
    SolveConversationRequest, SolveConversationResponse, StartConversationRequest,
    StartConversationResponse, SupportAttachment, SupportAttachmentKind, SupportAuthor,
    SupportContext, SupportConversationState, SupportError, SupportHours, SupportMediaType,
    SupportMessage, SupportModule, SupportScan, Team, hours, op,
};

/// Conversations of one page; one more is read to know whether there are others.
pub(crate) const PAGE: usize = 30;

/// Whose conversations a person who is not staff sees: of the company or shop for which the
/// person acts, else the own ones.
pub(crate) fn owner(principal: &Principal) -> Result<(String, PartyId), Fault> {
    let party = principal.party().ok_or_else(Fault::not_found)?;
    let owner = principal
        .acting_for()
        .map_or_else(|| party.to_string(), |a| a.whom().to_string());
    Ok((owner, party))
}

pub(crate) fn row_of(id: ConversationId) -> RowId {
    RowId::new(id.to_bytes())
}

pub(crate) fn uuid(row: RowId) -> Result<UuidText, Fault> {
    let hex = format!("{:032x}", u128::from_be_bytes(*row.as_bytes()));
    let mut text = String::new();
    for (place, c) in hex.chars().enumerate() {
        if matches!(place, 8 | 12 | 16 | 20) {
            text.push('-');
        }
        text.push(c);
    }
    UuidText::parse(&text).map_err(|_| Fault::Damaged("id"))
}

pub(crate) fn seconds(time: Duration) -> i64 {
    i64::try_from(time.as_secs()).unwrap_or(i64::MAX)
}

pub(crate) fn writable_now(row: &ConversationRow) -> Result<(), Fault> {
    let state = state_of(&row.3)?;
    let ended = state == SupportConversationState::Closed
        || state == SupportConversationState::Solved && !row.12;
    if ended {
        return Err(Fault::invalid("conversation_id"));
    }
    Ok(())
}

/// Who writes a message.
pub(crate) struct Written<'a> {
    pub(crate) author: SupportAuthor,
    pub(crate) text: Option<&'a str>,
    pub(crate) file: Option<SupportAttachment>,
}

impl<P: Ports> SupportModule<P> {
    pub(crate) async fn settings(&self) -> Result<Settings, Fault> {
        let settings = self.ports.settings().await;
        let settings = settings.filter(|s| !s.teams.is_empty());
        settings.ok_or_else(Fault::unanswered)
    }

    /// The words for secrets in this language; nothing where they are not known.
    pub(crate) async fn words(&self, language: &str) -> Result<Option<SecretWords>, Fault> {
        let language = Language::parse(language).map_err(|_| Fault::Damaged("language"))?;
        Ok(self.ports.secret_words(&language).await)
    }

    /// Locks the conversation and reads it. One of another owner does not exist.
    pub(crate) async fn locked(
        &self,
        tx: &mut Tx<'_>,
        id: ConversationId,
        owner: Option<&str>,
        settings: &Settings,
    ) -> Result<ConversationRow, Fault> {
        tx.lock::<LockConversation>(&[row_of(id)]).await?;
        let params = (row_of(id), seconds(settings.conversation_reopen));
        let row = tx.optional::<ConversationOf>(params).await?;
        row.filter(|r| owner.is_none_or(|o| r.1 == o))
            .ok_or_else(Fault::not_found)
    }

    /// Stores a message with the next number, moves the state to the other side and queues it
    /// for the external desk.
    pub(crate) async fn append(
        &self,
        tx: &mut Tx<'_>,
        settings: &Settings,
        conversation: RowId,
        written: Written<'_>,
    ) -> Result<SupportMessage, Fault> {
        let by_customer = written.author == SupportAuthor::Customer;
        let next = if by_customer {
            "waiting_staff"
        } else {
            "waiting_customer"
        };
        let answered = written.author == SupportAuthor::Staff;
        let (seq, at) = tx
            .optional::<WriteTurn>((conversation, next, answered))
            .await?
            .ok_or_else(Fault::not_found)?;
        let id = self.new_row();
        let body = written.text.map(|t| self.keys.seal(id, t.as_bytes()));
        let body = body.transpose()?;
        let file = written.file.as_ref().map(|f| row_from(&f.attachment_id));
        let params = (
            conversation,
            seq,
            id,
            written.author.code(),
            body.as_deref(),
            file.transpose()?,
            at,
        );
        tx.run::<InsertMessage>(params).await?;
        if settings.external_desk {
            tx.run::<QueueDesk>((conversation, "add", seq)).await?;
        }
        Ok(SupportMessage {
            seq: u32::try_from(seq).map_err(|_| Fault::Damaged("seq"))?,
            author: written.author,
            text: written.text.map(note).transpose()?,
            attachments: written.file.into_iter().collect(),
            created_at: at.0,
        })
    }

    /// The hours of a team with the median time to its first answers.
    pub(crate) async fn hours(
        &self,
        rx: &mut Rx<'_>,
        team: &Team,
        settings: &Settings,
    ) -> Result<SupportHours, Fault> {
        let params = (team.code.as_str(), i64::from(settings.wait_sample));
        let median = rx.optional::<WaitMedian>(params).await?.and_then(|r| r.0);
        self.hours_with(team, median)
    }

    fn hours_with(&self, team: &Team, median: Option<i64>) -> Result<SupportHours, Fault> {
        let (open_now, next) = hours::at(team, self.clock.now().unix_millis());
        let next = next.map(kit_ids::Instant::from_unix_millis).transpose();
        let wait = median.map(|s| kit_contract::Duration::parse(&format!("{s} s")));
        Ok(SupportHours {
            open_now,
            hours: PersonalText::new(hours::written(team)),
            next_opening: next.map_err(|_| Fault::Damaged("hours"))?,
            expected_wait: wait.transpose().map_err(|_| Fault::Damaged("hours"))?,
        })
    }

    /// The context of the page, only if the customer ticked it, and only what is the own.
    async fn context_of(
        &self,
        owner: &str,
        request: &StartConversationRequest,
    ) -> Result<SupportContext, Fault> {
        let ticked = request.context.as_ref().filter(|_| request.attach_context);
        let Some(context) = ticked else {
            return Ok(SupportContext::default_empty());
        };
        if let Some(movement) = context.movement_id {
            let owns = self.ports.owns_movement(owner, movement).await;
            owned(owns)?;
        }
        if let Some(card) = &context.card_id {
            owned(self.ports.owns_card(owner, &card.to_string()).await)?;
        }
        Ok(context.clone())
    }

    pub(crate) async fn start_conversation_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::StartConversation>,
        request: StartConversationRequest,
    ) -> Result<StartConversationResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let settings = self.settings().await?;
        let team = settings.teams.first().ok_or_else(Fault::unanswered)?;
        let (owner, party) = owner(admitted.principal())?;
        let context = self.context_of(&owner, &request).await?;
        let id = ConversationId::new(&*self.clock, &*self.random);
        let written = context.write().to_string();
        let params = (
            row_of(id),
            &*owner,
            RowId::new(party.to_bytes()),
            request.channel.code(),
            request.language.as_str(),
            team.code.as_str(),
            &*written,
            i64::from(settings.open_conversations),
        );
        let (word,) = tx
            .optional::<Start>(params)
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        if word == "too_many" {
            return Err(SupportError::TooManyConversations.into());
        }
        let words = self.words(request.language.as_str()).await?;
        let text = masked(note_text(&request.text), words.as_ref());
        if settings.assistant {
            let asker = admitted.principal().caller().word();
            tx.run::<JoinAssistant>((row_of(id), asker)).await?;
        }
        let written = Written {
            author: SupportAuthor::Customer,
            text: Some(&text),
            file: None,
        };
        self.append(tx, &settings, row_of(id), written).await?;
        let row = self.locked(tx, id, Some(&owner), &settings).await?;
        let params = (team.code.as_str(), i64::from(settings.wait_sample));
        let median = tx.optional::<WaitMedian>(params).await?.and_then(|r| r.0);
        let answer = StartConversationResponse {
            conversation: view(&row, false)?,
            hours: self.hours_with(team, median)?,
            notices: self.notices_in(tx, &request.language).await?,
        };
        once.keep_about(&self.keys, tx, row_of(id), &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn send_message_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SendMessage>,
        request: SendMessageRequest,
    ) -> Result<SendMessageResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let settings = self.settings().await?;
        let (owner, _) = owner(admitted.principal())?;
        let id = request.conversation_id;
        let row = self.locked(tx, id, Some(&owner), &settings).await?;
        writable_now(&row)?;
        let words = self.words(&row.5).await?;
        let text = masked(note_text(&request.text), words.as_ref());
        // Before the message: the mark is for the answer that stands last.
        if request.not_helped {
            tx.run::<NotHelped>((row_of(id),)).await?;
        }
        if request.ask_person {
            tx.run::<LeaveAssistant>((row_of(id), None)).await?;
        }
        let written = Written {
            author: SupportAuthor::Customer,
            text: Some(&text),
            file: None,
        };
        let message = self.append(tx, &settings, row_of(id), written).await?;
        let answer = SendMessageResponse {
            message,
            state: SupportConversationState::WaitingStaff,
        };
        once.keep_about(&self.keys, tx, row_of(id), &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn solve_conversation_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SolveConversation>,
        request: SolveConversationRequest,
    ) -> Result<SolveConversationResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let settings = self.settings().await?;
        let (owner, _) = owner(admitted.principal())?;
        let id = request.conversation_id;
        self.locked(tx, id, Some(&owner), &settings).await?;
        if tx.run::<Solve>((row_of(id),)).await? == 0 {
            return Err(Fault::invalid("conversation_id"));
        }
        if settings.external_desk {
            let ids = [row_of(id)];
            tx.run::<QueueClosed>((&ids,)).await?;
        }
        let row = self.locked(tx, id, Some(&owner), &settings).await?;
        let answer = SolveConversationResponse {
            conversation: view(&row, false)?,
        };
        once.keep_about(&self.keys, tx, row_of(id), &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn get_conversation_now<O: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        request: GetConversationRequest,
    ) -> Result<GetConversationResponse, Fault> {
        let settings = self.settings().await?;
        let id = row_of(request.conversation_id);
        let reopen = seconds(settings.conversation_reopen);
        let row = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    Ok::<_, Fault>(rx.optional::<ConversationOf>((id, reopen)).await?)
                })
            })
            .await?
            .ok_or_else(Fault::not_found)?;
        let staff = admitted.principal().staff_id();
        match staff {
            Some(staff) => self.may_see(staff, &row).await?,
            None if row.1 == owner(admitted.principal())?.0 => {}
            None => return Err(Fault::not_found()),
        }
        let team = settings.teams.iter().find(|t| t.code.as_str() == row.6);
        let team = team.or_else(|| settings.teams.first());
        let team = team.ok_or_else(Fault::unanswered)?;
        let after = i32::try_from(request.after_seq).unwrap_or(i32::MAX);
        let (this, settings) = (self, &settings);
        let (messages, hours) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let messages = rx.all::<Messages>((id, after)).await?;
                    let hours = this.hours(rx, team, settings).await?;
                    Ok::<_, Fault>((messages, hours))
                })
            })
            .await?;
        let messages = messages.into_iter().map(|m| self.message(m));
        let notes = match staff {
            Some(_) => self.notes(ctx, id).await?,
            None => Vec::new(),
        };
        Ok(GetConversationResponse {
            conversation: view(&row, staff.is_some())?,
            messages: messages.collect::<Result<_, _>>()?,
            hours,
            notes,
        })
    }

    fn message(&self, row: MessageRow) -> Result<SupportMessage, Fault> {
        let (id, seq, author, body, at, file, kind, media, size, scan) = row;
        let damaged = || Fault::Damaged("message");
        let text = body.map(|b| self.keys.open_text(id, &b)).transpose()?;
        let file = match (file, kind, media, size, scan) {
            (Some(file), Some(kind), Some(media), Some(size), Some(scan)) => {
                Some(SupportAttachment {
                    attachment_id: uuid(file)?,
                    kind: SupportAttachmentKind::of(&kind).ok_or_else(damaged)?,
                    media_type: SupportMediaType::of(&media).ok_or_else(damaged)?,
                    size_bytes: u64::try_from(size).map_err(|_| damaged())?,
                    scan: SupportScan::of(&scan).ok_or_else(damaged)?,
                })
            }
            _ => None,
        };
        Ok(SupportMessage {
            seq: u32::try_from(seq).map_err(|_| damaged())?,
            author: SupportAuthor::of(&author).ok_or_else(damaged)?,
            text: text.as_deref().map(note).transpose()?,
            attachments: file.into_iter().collect(),
            created_at: at.0,
        })
    }

    pub(crate) async fn list_conversations_now<O: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        request: ListConversationsRequest,
    ) -> Result<ListConversationsResponse, Fault> {
        let settings = self.settings().await?;
        let before = match &request.page_token {
            Some(token) => row_of(
                ConversationId::parse(token.as_str()).map_err(|_| Fault::invalid("page_token"))?,
            ),
            None => RowId::new([0xff; 16]),
        };
        let state = request.state.map(SupportConversationState::code);
        let staff = admitted.principal().staff_id();
        let ids = if let Some(staff) = staff {
            self.staff_list(ctx, staff, request.party_id, state, before)
                .await?
        } else {
            let (owner, party) = owner(admitted.principal())?;
            if request.party_id.is_some_and(|p| p != party) {
                return Err(Fault::not_found());
            }
            ctx.read_boxed(|rx| {
                let owner = owner.clone();
                Box::pin(async move {
                    Ok::<_, Fault>(rx.all::<ListOwn>((&owner, state, before)).await?)
                })
            })
            .await?
        };
        let more = ids.len() > PAGE;
        let ids: Vec<RowId> = ids.into_iter().take(PAGE).map(|r| r.0).collect();
        let next = ids.last().filter(|_| more);
        let next = next.map(|row| token_of(*row)).transpose()?;
        let reopen = seconds(settings.conversation_reopen);
        let rows = ctx
            .read_boxed(|rx| {
                let ids = ids.clone();
                Box::pin(
                    async move { Ok::<_, Fault>(rx.all::<Conversations>((&ids, reopen)).await?) },
                )
            })
            .await?;
        let mut conversations = Vec::new();
        for row in &rows {
            if match staff {
                Some(staff) => self.may_see(staff, row).await.is_ok(),
                None => true,
            } {
                conversations.push(view(row, staff.is_some())?);
            }
        }
        Ok(ListConversationsResponse {
            conversations,
            next_page_token: next,
        })
    }
}

/// Only a clear yes lets the object of the page be attached.
fn owned(answer: Option<bool>) -> Result<(), Fault> {
    match answer {
        Some(true) => Ok(()),
        Some(false) => Err(Fault::not_found()),
        None => Err(Fault::unanswered()),
    }
}

fn token_of(row: RowId) -> Result<Token, Fault> {
    let damaged = || Fault::Damaged("token");
    let id = ConversationId::from_bytes(*row.as_bytes()).map_err(|_| damaged())?;
    Token::parse(&id.to_string()).map_err(|_| damaged())
}

/// The row that a page token names.
pub(crate) fn row_of_token(token: &Token) -> Result<RowId, Fault> {
    let number = u128::from_str_radix(token.as_str(), 16);
    let number = number.map_err(|_| Fault::invalid("pageToken"))?;
    Ok(RowId::new(number.to_be_bytes()))
}

pub(crate) fn note(text: &str) -> Result<PersonalNote, Fault> {
    PersonalNote::parse(text.to_owned()).map_err(|_| Fault::invalid("text"))
}

pub(crate) fn row_from(id: &UuidText) -> Result<RowId, Fault> {
    let digits: String = id.as_str().chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&digits, 16).map_err(|_| Fault::Damaged("id"))?;
    Ok(RowId::new(number.to_be_bytes()))
}

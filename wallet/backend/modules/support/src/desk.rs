// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The external help desk (SUP-020, SUP-021): the module keeps its own copy, queues what the
//! desk has not yet taken, and applies each update of the desk once.

use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::{ConversationId, PartyId};

use crate::content::named;
use crate::convo::Written;
use crate::fault::Fault;
use crate::queries::{
    AdvanceDesk, Delivered, DeskMessage as Read, DeskRow, FindTicket, NoteUpdate, Parts, SetTicket,
    Solve, TakeDesk,
};
use crate::secrets::masked;
use crate::tell::replied;
use crate::{DeskMessage, Ports, SupportAuthor, SupportMediaType, SupportModule};

/// How long a taken entry is left to whoever took it.
const RETRY_SECONDS: i64 = 30;

/// `TicketUpdated` of the connector `support_desk`, after the connectors have checked who
/// sent it.
pub struct DeskUpdate<'a> {
    /// `ticket_ref`.
    pub ticket: &'a str,
    /// `update_ref`.
    pub update: &'a str,
    /// `position`.
    pub position: u32,
    /// The desk has closed the ticket.
    pub closed: bool,
    /// What the desk answers.
    pub text: Option<&'a str>,
}

fn cause() -> Cause {
    Cause::operation("support.Desk")
}

impl<P: Ports> SupportModule<P> {
    /// Hands the oldest waiting entry of one conversation to the desk; `false` if none is due.
    /// What the desk does not take stays and is tried again.
    ///
    /// # Errors
    /// Of the database, or a stored value that cannot be read.
    pub async fn deliver_next(&self, ctx: &mut Context) -> Result<bool, crate::SweepFailed> {
        Ok(self.deliver_one(ctx).await?)
    }

    async fn deliver_one(&self, ctx: &mut Context) -> Result<bool, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "support.desk",
            "deliver_one 1",
            Moment::BeforeChange,
        ));
        let taken = ctx
            .transaction_boxed(cause(), |tx| {
                Box::pin(async move {
                    let mut rows = tx.take::<TakeDesk>((RETRY_SECONDS,)).await?;
                    Ok::<_, Fault>(rows.pop())
                })
            })
            .await?;
        let Some((entry, conversation, kind, seq)) = taken else {
            return Ok(false);
        };
        let row: DeskRow = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let row = rx.optional::<Read>((conversation, seq)).await?;
                    row.ok_or(Fault::Damaged("conversation"))
                })
            })
            .await?;
        let ticket = if kind == "close" {
            self.boundaries.step_boundary(Boundary::new(
                "support.desk",
                "deliver_one 2",
                Moment::BeforeSending,
            ));
            match &row.2 {
                Some(ticket) if self.ports.close_ticket(ticket).await.is_none() => {
                    return Ok(true);
                }
                _ => None,
            }
        } else {
            self.boundaries.step_boundary(Boundary::new(
                "support.desk",
                "deliver_one 3",
                Moment::BeforeStoring,
            ));
            match self.send(ctx, conversation, seq, &row).await? {
                Some(ticket) => ticket,
                None => return Ok(true),
            }
        };
        self.boundaries.step_boundary(Boundary::new(
            "support.desk",
            "deliver_one 4",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(cause(), |tx| {
            let ticket = ticket.clone();
            Box::pin(async move {
                if let Some(ticket) = ticket {
                    tx.run::<SetTicket>((conversation, &ticket)).await?;
                }
                tx.run::<Delivered>((entry,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(true)
    }

    /// Sends one message; nothing if the desk did not take it, else the reference of a ticket
    /// that was made for it.
    async fn send(
        &self,
        ctx: &mut Context,
        conversation: RowId,
        seq: i32,
        row: &DeskRow,
    ) -> Result<Option<Option<String>>, Fault> {
        let (party, team, ticket, message, author, body, file, media, scan, _) = row;
        let party = PartyId::from_bytes(*party.as_bytes()).map_err(|_| Fault::Damaged("party"))?;
        let Some(customer) = self.ports.pseudonym(party).await else {
            return Ok(None);
        };
        let text = match (message, body) {
            (Some(id), Some(body)) => self.keys.open_text(*id, body)?,
            _ => String::new(),
        };
        let file = file.filter(|_| scan.as_deref() == Some("clean"));
        let content = match file {
            Some(id) => {
                self.boundaries.step_boundary(Boundary::new(
                    "support.desk",
                    "send 1",
                    Moment::BeforeChange,
                ));
                let sealed = ctx
                    .transaction_boxed(cause(), |tx| {
                        Box::pin(async move { Ok::<_, Fault>(tx.all::<Parts>((id,)).await?) })
                    })
                    .await?;
                Some(self.joined(&sealed)?)
            }
            None => None,
        };
        let media = media.as_deref().and_then(SupportMediaType::of);
        let key = ConversationId::from_bytes(*conversation.as_bytes())
            .map_err(|_| Fault::Damaged("id"))?
            .to_string();
        let message = DeskMessage {
            conversation: &key,
            customer: &customer,
            topic: team,
            position: seq,
            by_staff: author.as_deref() == Some("staff"),
            text: &text,
            file: media.map(named).zip(content.as_deref()),
        };
        self.boundaries.step_boundary(Boundary::new(
            "support.desk",
            "send 2",
            Moment::BeforeSending,
        ));
        Ok(match ticket {
            Some(ticket) => self.ports.add_message(ticket, message).await.map(|()| None),
            None => self.ports.create_ticket(message).await.map(Some),
        })
    }

    /// Applies an update of the desk. A repeated or late one has no effect.
    ///
    /// # Errors
    /// `false` in the answer is no error; an unknown ticket and the database are.
    pub async fn ticket_updated(
        &self,
        ctx: &mut Context,
        update: DeskUpdate<'_>,
    ) -> Result<bool, crate::SweepFailed> {
        Ok(self.apply(ctx, &update).await?)
    }

    async fn apply(&self, ctx: &mut Context, update: &DeskUpdate<'_>) -> Result<bool, Fault> {
        let settings = self.settings().await?;
        if !settings.external_desk {
            return Err(Fault::General(kit_errors::GeneralError::FeatureDisabled));
        }
        let reference_of_ticket = update.ticket.to_owned();
        let conversation = ctx
            .read_boxed(|rx| {
                let ticket = reference_of_ticket.clone();
                Box::pin(
                    async move { Ok::<_, Fault>(rx.optional::<FindTicket>((&ticket,)).await?) },
                )
            })
            .await?
            .ok_or_else(Fault::not_found)?;
        let (conversation, language) = conversation;
        let id = ConversationId::from_bytes(*conversation.as_bytes())
            .map_err(|_| Fault::Damaged("id"))?;
        let words = self.words(&language).await?;
        let text = update.text.filter(|t| !t.is_empty());
        let text = text.map(|t| masked(t, words.as_ref()));
        let reference = update.update.to_owned();
        let (position, closed) = (i64::from(update.position), update.closed);
        let (this, settings) = (self, &settings);
        self.boundaries.step_boundary(Boundary::new(
            "support.desk",
            "apply 1",
            Moment::BeforeChange,
        ));
        ctx.transaction(cause(), async |tx| {
            let row = this.locked(tx, id, None, settings).await?;
            let new = tx
                .run::<NoteUpdate>((conversation, &reference, position))
                .await?;
            if new == 0 || tx.run::<AdvanceDesk>((conversation, position)).await? == 0 {
                return Ok::<_, Fault>(false);
            }
            let open = matches!(row.3.as_str(), "waiting_staff" | "waiting_customer");
            if let Some(text) = text.as_deref().filter(|_| open) {
                let written = Written {
                    author: SupportAuthor::Staff,
                    text: Some(text),
                    file: None,
                };
                // What the desk wrote is not sent back to it.
                let mut own = settings.clone();
                own.external_desk = false;
                this.append(tx, &own, conversation, written).await?;
                replied(tx, id, row.2).await?;
            }
            if closed && open {
                tx.run::<Solve>((conversation,)).await?;
            }
            Ok(true)
        })
        .await
    }
}

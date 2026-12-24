// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Handling an event once, and only from the part that may send it.

use std::marker::PhantomData;

use kit_db::{Cause, Constraint, Context, DbError, FirstStep, Owner, RowId, Tx, Unless, Work};
use kit_ids::CellId;
use serde_json::Value;

use crate::envelope::Envelope;
use crate::queries::{FindNoted, NoteEvent};

/// Why an event was not accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NotAccepted {
    /// The event comes from another cell.
    #[error("the event is of another cell")]
    OtherCell,
    /// The part of the sender does not contain the module that defines the type.
    #[error("the sender may not send this type")]
    NotItsType,
}

/// A module by its two names in the module map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Definer<'a> {
    /// The name of the module, which stands in the source of an event.
    pub module: &'a str,
    /// The name of its package and schema, with which its types begin.
    pub schema: &'a str,
}

/// The part that sends, as its certificate names it, never as the event says.
#[derive(Debug, Clone, Copy)]
pub struct Sender<'a> {
    cell: CellId,
    modules: &'a [Definer<'a>],
}

impl<'a> Sender<'a> {
    /// The part of this cell that contains these modules.
    #[must_use]
    pub const fn new(cell: CellId, modules: &'a [Definer<'a>]) -> Self {
        Self { cell, modules }
    }

    /// Turns an envelope into news. Only this can make news.
    ///
    /// # Errors
    /// `OtherCell`, and `NotItsType` when another part defines the type.
    pub fn accept(&self, envelope: Envelope) -> Result<News, NotAccepted> {
        if envelope.cell != self.cell {
            return Err(NotAccepted::OtherCell);
        }
        let definer = Definer {
            module: envelope.source(),
            schema: envelope.schema(),
        };
        if !self.modules.contains(&definer) {
            return Err(NotAccepted::NotItsType);
        }
        Ok(News(envelope))
    }
}

/// An event from the part of the module that defines its type. It is news and never an order: a
/// receiver that would move money, change a right or release personal data reads the fact from
/// its owner first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct News(Envelope);

impl News {
    /// The envelope.
    #[must_use]
    pub const fn envelope(&self) -> &Envelope {
        &self.0
    }

    /// The type and the data, for `EventSet::read` of the module that defines them. The
    /// receiver acknowledges and ignores a type that it does not know.
    #[must_use]
    pub fn content(&self) -> (&str, &Value) {
        (self.0.kind(), &self.0.data)
    }
}

/// What became of an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Handled<T> {
    /// This call has handled it.
    Now(T),
    /// It was handled before; nothing was changed.
    Before,
}

/// Notes the event in the inbox, or finds it there.
struct Note<'a, M> {
    envelope: &'a Envelope,
    module: PhantomData<fn() -> M>,
}

impl<M: Owner> FirstStep for Note<'_, M> {
    /// Whether it was this event that has the number, and not another one.
    type Known = bool;

    async fn decide(&self, tx: &mut Tx<'_>) -> Result<Option<bool>, DbError> {
        let envelope = self.envelope;
        let id = RowId::new(envelope.id().to_bytes());
        let place = (envelope.source(), envelope.subject());
        let values = (place.0, place.1, envelope.sequence(), id);
        if tx.optional::<NoteEvent<M>>(values).await?.is_some() {
            return Ok(None);
        }
        let noted = tx.optional::<FindNoted<M>>(place).await?;
        let another =
            noted.is_some_and(|(number, known)| number == envelope.sequence() && known != id);
        Ok(Some(!another))
    }
}

/// Does the work of a module on an event in one transaction with the note that the event is
/// handled. However often and wherever the event arrives, the work has one effect. The work is
/// written as `|tx| Box::pin(async move { … })`.
///
/// Facts that the work needs from other modules are read before, with the same context.
///
/// # Errors
/// Those of the work, and every `DbError` of the transaction. `Refused` with the name
/// `kit_inbox_order` if another event with the same number was handled: then the sender has
/// given a number twice, and a person has to look at it.
pub async fn receive<'env, M, T, X, F>(
    ctx: &mut Context,
    _: M,
    news: &News,
    cause: Cause,
    work: F,
) -> Result<Handled<T>, X>
where
    M: Owner,
    X: From<DbError>,
    F: for<'t> FnMut(&'t mut Tx<'env>) -> Work<'t, T, X> + Send,
{
    let note = Note::<M> {
        envelope: news.envelope(),
        module: PhantomData,
    };
    match ctx.transaction_unless(cause, &note, work).await? {
        Unless::Done(value) => Ok(Handled::Now(value)),
        Unless::Known(true) => Ok(Handled::Before),
        Unless::Known(false) => Err(DbError::Refused {
            kind: Constraint::Unique,
            name: "kit_inbox_order".to_owned(),
        }
        .into()),
    }
}

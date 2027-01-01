// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Rows, faults, repeats with a key, answers and events.

use core::time::Duration;

use kit_contract::{Admitted, Declared, Halt, Refusal, Wire};
use kit_db::{DbError, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{CardId, Instant};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::queries::{
    CardByRef, HolderOf, InsertCard, KeepAnswer, LockCard, ReadCard, ReadControls, SaveCard,
    SaveControls, TakeKey,
};
use crate::{CardError, CardEvent};

/// Why something is not done.
#[derive(Debug)]
pub(crate) enum Fault {
    Card(CardError),
    General(GeneralError),
    Database(#[expect(dead_code, reason = "for the reader of a debugger")] DbError),
    /// A stored or received value that the program cannot read.
    Damaged(#[expect(dead_code, reason = "for the reader of a debugger")] &'static str),
}

impl From<DbError> for Fault {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

impl From<CardError> for Fault {
    fn from(error: CardError) -> Self {
        Self::Card(error)
    }
}

impl From<GeneralError> for Fault {
    fn from(error: GeneralError) -> Self {
        Self::General(error)
    }
}

impl From<Fault> for Refusal<CardError> {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Card(error) => error.into(),
            Fault::General(error) => error.into(),
            // Nothing is known about the reason, and nothing is said to be done.
            Fault::Database(_) => GeneralError::DependencyUnavailable {
                after: Duration::from_secs(1),
            }
            .into(),
            Fault::Damaged(_) => GeneralError::StoppedForSafety.into(),
        }
    }
}

impl From<Fault> for Halt<CardError> {
    fn from(fault: Fault) -> Self {
        Refusal::from(fault).into()
    }
}

pub(crate) fn not_found() -> Fault {
    Fault::General(GeneralError::NotFound)
}

pub(crate) fn refused(error: CardError) -> Fault {
    Fault::Card(error)
}

/// The row of a card, as the column names say.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Row {
    pub(crate) id: String,
    pub(crate) holder: String,
    pub(crate) controller: Option<String>,
    pub(crate) connector: Option<String>,
    pub(crate) processor_ref: Option<String>,
    pub(crate) last_four: Option<String>,
    pub(crate) scheme: Option<String>,
    pub(crate) kind: String,
    pub(crate) form: String,
    pub(crate) product_code: String,
    pub(crate) design_code: String,
    pub(crate) name_form: String,
    pub(crate) funding_ref: String,
    pub(crate) currency: String,
    pub(crate) expiry_month: Option<String>,
    pub(crate) state: String,
    pub(crate) block_reason: Option<String>,
    pub(crate) frozen_by: Option<String>,
    pub(crate) address_ref: Option<String>,
    pub(crate) branch_code: Option<String>,
    pub(crate) tracking_state: Option<String>,
    pub(crate) tracking_ref: Option<String>,
    pub(crate) replaces_id: Option<String>,
    pub(crate) replaced_by_id: Option<String>,
    pub(crate) activation_failures: u32,
    pub(crate) fee_minor: Option<i64>,
    pub(crate) fee_state: String,
    pub(crate) reminded: bool,
    pub(crate) processor_position: i64,
    pub(crate) state_unsent: bool,
    pub(crate) controls_unsent: bool,
    pub(crate) version: i64,
    pub(crate) created_ms: i64,
    pub(crate) sent_ms: Option<i64>,
    pub(crate) activated_ms: Option<i64>,
    pub(crate) closed_ms: Option<i64>,
}

/// The moment as text, as the interface writes it.
pub(crate) fn moment(millis: i64) -> Result<String, Fault> {
    let instant = Instant::from_unix_millis(millis).map_err(|_| Fault::Damaged("instant"))?;
    Ok(instant.to_string())
}

/// Reads a message of the interface from what the module has put together.
pub(crate) fn message<T: Wire>(value: Value) -> Result<T, Fault> {
    T::accept(without_nulls(value)).map_err(|_| Fault::Damaged("answer"))
}

fn without_nulls(value: Value) -> Value {
    match value {
        Value::Object(fields) => Value::Object(
            fields
                .into_iter()
                .filter(|(_, value)| !value.is_null())
                .map(|(name, value)| (name, without_nulls(value)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(without_nulls).collect()),
        other => other,
    }
}

impl Row {
    pub(crate) fn read(text: &str) -> Result<Self, Fault> {
        serde_json::from_str(text).map_err(|_| Fault::Damaged("card"))
    }

    pub(crate) fn card_id(&self) -> Result<CardId, Fault> {
        CardId::parse(&self.id).map_err(|_| Fault::Damaged("card"))
    }

    /// Whether this person uses or controls the card.
    pub(crate) fn belongs_to(&self, party: &str) -> bool {
        self.holder == party || self.controller.as_deref() == Some(party)
    }

    pub(crate) fn is_final(&self) -> bool {
        ["replaced", "cancelled", "expired"].contains(&self.state.as_str())
    }

    /// The card as the interface shows it: never more than the last four digits.
    pub(crate) fn view(&self) -> Result<Value, Fault> {
        let upper = |text: &str| text.to_ascii_uppercase();
        let at = |millis: Option<i64>| millis.map(moment).transpose();
        Ok(json!({
            "id": self.id, "holderPartyId": self.holder,
            "controllerPartyId": self.controller, "lastFour": self.last_four,
            "scheme": self.scheme, "kind": format!("CARD_KIND_{}", upper(&self.kind)),
            "form": format!("CARD_FORM_{}", upper(&self.form)),
            "productCode": self.product_code, "designCode": self.design_code,
            "fundingRef": self.funding_ref, "expiryMonth": self.expiry_month,
            "state": format!("CARD_STATE_{}", upper(&self.state)),
            "blockReason": self.block_reason.as_deref()
                .map(|r| format!("CARD_BLOCK_REASON_{}", upper(r))),
            "trackingState": self.tracking_state, "replacesId": self.replaces_id,
            "replacedById": self.replaced_by_id, "etag": self.version.to_string(),
            "createdAt": moment(self.created_ms)?, "activatedAt": at(self.activated_ms)?,
            "closedAt": at(self.closed_ms)?,
        }))
    }

    /// Refuses a caller who read another version (`CRD-028`).
    pub(crate) fn unchanged(&self, etag: Option<&str>) -> Result<(), Fault> {
        match etag {
            Some(etag) if etag != self.version.to_string() => {
                Err(GeneralError::ChangedMeanwhile.into())
            }
            _ => Ok(()),
        }
    }
}

/// The card with its row locked until the transaction ends.
pub(crate) async fn lock(tx: &mut Tx<'_>, id: &str) -> Result<Row, Fault> {
    let key = CardId::parse(id).map_err(|_| not_found())?;
    let found = tx
        .lock::<LockCard>(&[RowId::new(key.to_bytes())])
        .await?
        .into_iter()
        .next();
    Row::read(&found.ok_or_else(not_found)?.0)
}

/// Locks a card and the card that it replaces with one statement: rows are locked in the order
/// of their IDs, and the new card may end the old one.
pub(crate) async fn lock_with_replaced(tx: &mut Tx<'_>, id: &str) -> Result<Row, Fault> {
    let replaces = read(tx, id).await?.replaces_id;
    let mut keys = Vec::new();
    for id in [Some(id), replaces.as_deref()].into_iter().flatten() {
        let key = CardId::parse(id).map_err(|_| not_found())?;
        keys.push(RowId::new(key.to_bytes()));
    }
    tx.lock::<LockCard>(&keys).await?;
    lock(tx, id).await
}

pub(crate) async fn read(tx: &mut Tx<'_>, id: &str) -> Result<Row, Fault> {
    let found = tx.optional::<ReadCard>((id,)).await?;
    Row::read(&found.ok_or_else(not_found)?.0)
}

/// The card of a reference of this processor; no other processor finds it.
pub(crate) async fn by_reference(
    tx: &mut Tx<'_>,
    connector: &str,
    card_ref: &str,
) -> Result<String, Fault> {
    let found = tx.optional::<CardByRef>((connector, card_ref)).await?;
    Ok(found.ok_or_else(not_found)?.0)
}

pub(crate) async fn insert(tx: &mut Tx<'_>, row: &Row) -> Result<(), Fault> {
    let text = serde_json::to_string(row).map_err(|_| Fault::Damaged("card"))?;
    tx.run::<InsertCard>((&text,)).await?;
    Ok(())
}

/// Saves the locked row and reads it again, with its new version.
pub(crate) async fn save(tx: &mut Tx<'_>, row: &Row) -> Result<Row, Fault> {
    let text = serde_json::to_string(row).map_err(|_| Fault::Damaged("card"))?;
    tx.run::<SaveCard>((&row.id, &text)).await?;
    lock(tx, &row.id).await
}

/// The controls of a card. The times are milliseconds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Controls {
    /// Online, abroad, contactless, cash machine, magnetic stripe.
    pub(crate) switches: [bool; 5],
    pub(crate) blocked: Vec<String>,
    /// Blocked categories that wait to be switched on, with the time.
    pub(crate) unlocks: Vec<(String, i64)>,
    pub(crate) regions: Vec<String>,
    /// Permissions that end by themselves, with the time.
    pub(crate) temporary: Vec<(String, i64)>,
    pub(crate) merchants: Vec<String>,
    /// Kept in columns of their own.
    #[serde(skip)]
    pub(crate) limits: [Option<i64>; 3],
}

pub(crate) async fn controls(tx: &mut Tx<'_>, card: &str) -> Result<Controls, Fault> {
    let found = tx.optional::<ReadControls>((card,)).await?;
    let (payment, day, month, settings, _) = found.ok_or(Fault::Damaged("controls"))?;
    let mut read: Controls =
        serde_json::from_str(&settings).map_err(|_| Fault::Damaged("controls"))?;
    read.limits = [payment, day, month];
    Ok(read)
}

pub(crate) async fn save_controls(
    tx: &mut Tx<'_>,
    card: &str,
    controls: &Controls,
) -> Result<(), Fault> {
    let text = serde_json::to_string(controls).map_err(|_| Fault::Damaged("controls"))?;
    let [payment, day, month] = controls.limits;
    tx.run::<SaveControls>((card, payment, day, month, &text))
        .await?;
    Ok(())
}

/// A change that was asked for under a key.
/// What is stored under a key.
pub(crate) enum Stored<A> {
    New,
    /// The change is made, the steps outside are not all taken: the IDs to go on with.
    Pending(String),
    Answered(Box<A>),
}

#[derive(Clone)]
pub(crate) struct Once {
    caller: String,
    operation: &'static str,
    key: String,
    content: String,
}

impl Once {
    pub(crate) fn of<O: Declared>(admitted: &Admitted<O>, content: &Value) -> Result<Self, Fault> {
        let principal = admitted.principal();
        let key = admitted.key().ok_or(Fault::Damaged("key"))?;
        Ok(Self {
            caller: format!("{}:{}", principal.caller().word(), principal.name()),
            operation: O::OPERATION.name,
            key: key.to_string(),
            content: content.to_string(),
        })
    }

    /// The first answer of this key, or nothing where the change is still to be made. Until the
    /// transaction ends, nobody else can use the key.
    pub(crate) async fn first(&self, tx: &mut Tx<'_>) -> Result<Option<String>, Fault> {
        let params = (&*self.caller, self.operation, &*self.key, &*self.content);
        let found = tx.optional::<TakeKey>(params).await?;
        let (outcome, answer) = found.ok_or(Fault::Damaged("answer"))?;
        match outcome.as_str() {
            "NEW" => Ok(None),
            "SAME" => Ok(Some(answer.ok_or(Fault::Damaged("answer"))?)),
            "BUSY" => Err(GeneralError::StillRunning {
                after: Duration::from_secs(1),
            }
            .into()),
            "KEY_REUSED" => Err(GeneralError::KeyReused.into()),
            _ => Err(Fault::Damaged("outcome")),
        }
    }

    /// Keeps the answer; without one the key is taken while a step outside is made.
    pub(crate) async fn keep(&self, tx: &mut Tx<'_>, answer: Option<&str>) -> Result<(), Fault> {
        let params = (
            &*self.caller,
            self.operation,
            &*self.key,
            &*self.content,
            answer,
        );
        tx.run::<KeepAnswer>(params).await?;
        Ok(())
    }

    /// The caller and the key: a step outside that must happen once takes this.
    pub(crate) fn scoped_key(&self) -> String {
        format!("{}:{}", self.caller, self.key)
    }

    /// The first answer as its message.
    pub(crate) async fn answered<A: Wire>(&self, tx: &mut Tx<'_>) -> Result<Option<A>, Fault> {
        let Some(text) = self.first(tx).await? else {
            return Ok(None);
        };
        let value = serde_json::from_str(&text).map_err(|_| Fault::Damaged("answer"))?;
        message(value).map(Some)
    }

    pub(crate) async fn stored<A: Wire>(&self, tx: &mut Tx<'_>) -> Result<Stored<A>, Fault> {
        let Some(text) = self.first(tx).await? else {
            return Ok(Stored::New);
        };
        if let Some(ids) = text.strip_prefix('?') {
            return Ok(Stored::Pending(ids.to_owned()));
        }
        let value = serde_json::from_str(&text).map_err(|_| Fault::Damaged("answer"))?;
        Ok(Stored::Answered(Box::new(message(value)?)))
    }

    /// Takes the key for a change whose answer comes after the steps outside.
    pub(crate) async fn pending(&self, tx: &mut Tx<'_>, ids: &str) -> Result<(), Fault> {
        self.keep(tx, Some(&format!("?{ids}"))).await
    }

    /// Keeps the answer unless there is one already, and gives the one that is kept.
    pub(crate) async fn finalise<A: Wire>(&self, tx: &mut Tx<'_>, answer: A) -> Result<A, Fault> {
        self.keep(tx, Some(&answer.write().to_string())).await?;
        let kept = self.answered(tx).await?;
        kept.ok_or(Fault::Damaged("answer"))
    }

    pub(crate) async fn answer<A: Wire>(&self, tx: &mut Tx<'_>, answer: A) -> Result<A, Fault> {
        self.keep(tx, Some(&answer.write().to_string())).await?;
        Ok(answer)
    }
}

/// Writes an event into the transaction of its change. No event holds personal data.
pub(crate) async fn tell<E: Wire>(
    tx: &mut Tx<'_>,
    card: &str,
    kind: fn(E) -> CardEvent,
    mut data: Value,
) -> Result<(), Fault> {
    let holder = tx.optional::<HolderOf>((card,)).await?;
    let (holder,) = holder.ok_or(Fault::Damaged("holder"))?;
    if let Value::Object(fields) = &mut data {
        fields.insert("partyId".to_owned(), holder.into());
    }
    let event = kind(message(data)?);
    kit_events::write(tx, card, &event).await?;
    Ok(())
}

kit_events::published!(CardEvent: source = "cards", module = crate::Storage, subscribers = [
    "messages" => [
        "card.activated.v1",
        "card.activationDue.v1",
        "card.blocked.v1",
        "card.cancelled.v1",
        "card.cashEnded.v1",
        "card.cashGiven.v1",
        "card.controlsChanged.v1",
        "card.debtBooked.v1",
        "card.deliveryChanged.v1",
        "card.disputeChanged.v1",
        "card.disputeRaised.v1",
        "card.expiring.v1",
        "card.fraudSuspected.v1",
        "card.frozen.v1",
        "card.issued.v1",
        "card.onlineApprovalRequested.v1",
        "card.paymentRefused.v1",
        "card.replaced.v1",
        "card.tokenChanged.v1",
        "card.unfrozen.v1",
    ],
]);

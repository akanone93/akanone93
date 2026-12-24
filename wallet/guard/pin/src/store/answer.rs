// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What became of a call that opens envelopes, under the key of the caller. A repeat gets the
//! stored answer, and a call that was interrupted goes on where it stood.

use proofs::{Hash, Instant, PartyId, PinChannel, PinWay, Text, Word as _};
use tokio_postgres::Row;

use super::{At, ODD_ROW, Tx, hash, word};
use crate::PinError;
use crate::rules::weak::rest;

/// Which operation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Call {
    CheckPin,
    SetPin,
}

impl Call {
    const fn name(self) -> &'static str {
        match self {
            Self::CheckPin => "check_pin",
            Self::SetPin => "set_pin",
        }
    }
}

/// Which call: the operation and the key of the caller.
#[derive(Clone, Copy)]
pub(crate) struct Slot<'a> {
    pub(crate) call: Call,
    pub(crate) key: &'a str,
}

/// What is fixed when a call begins.
pub(crate) struct Head<'a> {
    pub(crate) request: Hash,
    pub(crate) party: &'a PartyId,
    pub(crate) channel: PinChannel,
    /// The device, or the session on USSD.
    pub(crate) device: &'a Text,
    /// The clock of the phone or gateway.
    pub(crate) typed_at: Instant,
    pub(crate) now: Instant,
}

/// A stored call.
pub(crate) struct Answer {
    pub(crate) request: Hash,
    pub(crate) channel: PinChannel,
    pub(crate) device: Text,
    pub(crate) step: Step,
}

/// How far a call has come.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Step {
    /// The numbers are used; no attempt was needed.
    Begun,
    /// An attempt is counted as wrong; the PIN was not compared, or nobody knows.
    Counted(Attempt),
    /// The attempt was taken back.
    TakenBack,
    /// The PIN was right or was set; the proof is fixed but not signed.
    Right(Set, Named),
    /// The final answer.
    Refused(Refused),
    /// The final answer, with the signed proof where there is one.
    Done(Set, Option<String>),
}

/// The place of an attempt in the count.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Attempt {
    pub(crate) round: i64,
    pub(crate) tries: u32,
}

/// When and how the present PIN was set.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Set {
    pub(crate) at: Instant,
    pub(crate) way: PinWay,
}

/// What makes two signatures of one proof the same statement.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Named {
    pub(crate) id: Text,
    pub(crate) at: Instant,
}

/// A refusal that is stored, because a number was used or an attempt counted for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Refused {
    Wait(Instant),
    Locked,
    TooWeak,
    UsedBefore,
    EnvelopeInvalid,
    Wrong(u32),
    EntriesDiffer,
}

impl Refused {
    /// The error for the caller; a waiting time is what is left of it now.
    pub(crate) fn error(self, now: Instant) -> PinError {
        match self {
            Self::Wait(until) => PinError::Wait {
                after: rest(until, now),
            },
            Self::Locked => PinError::Locked,
            Self::TooWeak => PinError::TooWeak,
            Self::UsedBefore => PinError::UsedBefore,
            Self::EnvelopeInvalid => PinError::EnvelopeInvalid,
            Self::Wrong(attempts_left) => PinError::Wrong { attempts_left },
            Self::EntriesDiffer => PinError::EntriesDiffer,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Wait(_) => "wait",
            Self::Locked => "locked",
            Self::TooWeak => "too_weak",
            Self::UsedBefore => "used_before",
            Self::EnvelopeInvalid => "envelope_invalid",
            Self::Wrong(_) => "wrong",
            Self::EntriesDiffer => "entries_differ",
        }
    }
}

const COLUMNS: &str = "SELECT request, channel, device, state, round, try, refusal, \
     refusal_left, refusal_until, pin_set, pin_way::text, proof_id, proof_at, proof \
     FROM pin.answer WHERE call = $1 AND key = $2";

pub(crate) async fn find(tx: &Tx<'_>, slot: Slot<'_>) -> Result<Option<Answer>, PinError> {
    let statement = tx.prepare_cached(COLUMNS).await?;
    let row = tx
        .query_opt(&statement, &[&slot.call.name(), &slot.key])
        .await?;
    row.map(|row| read(&row)).transpose()
}

fn read(row: &Row) -> Result<Answer, PinError> {
    Ok(Answer {
        request: hash(row.try_get(0)?)?,
        channel: word(row.try_get(1)?)?,
        device: word(row.try_get(2)?)?,
        step: step(row)?,
    })
}

fn step(row: &Row) -> Result<Step, PinError> {
    match row.try_get::<_, &str>(3)? {
        "begun" => Ok(Step::Begun),
        "counted" => Ok(Step::Counted(Attempt {
            round: row.try_get(4)?,
            tries: small(row.try_get(5)?)?,
        })),
        "taken_back" => Ok(Step::TakenBack),
        "right" => Ok(Step::Right(
            set(row)?,
            Named {
                id: word(row.try_get(11)?)?,
                at: row.try_get::<_, At>(12)?.0,
            },
        )),
        "done" => match row.try_get::<_, Option<&str>>(6)? {
            Some(name) => refused(name, row).map(Step::Refused),
            None => Ok(Step::Done(set(row)?, row.try_get(13)?)),
        },
        _ => Err(ODD_ROW),
    }
}

fn set(row: &Row) -> Result<Set, PinError> {
    Ok(Set {
        at: row.try_get::<_, At>(9)?.0,
        way: word(row.try_get(10)?)?,
    })
}

fn refused(name: &str, row: &Row) -> Result<Refused, PinError> {
    Ok(match name {
        "wait" => Refused::Wait(row.try_get::<_, At>(8)?.0),
        "locked" => Refused::Locked,
        "too_weak" => Refused::TooWeak,
        "used_before" => Refused::UsedBefore,
        "envelope_invalid" => Refused::EnvelopeInvalid,
        "wrong" => Refused::Wrong(small(row.try_get(7)?)?),
        "entries_differ" => Refused::EntriesDiffer,
        _ => return Err(ODD_ROW),
    })
}

fn small(number: i16) -> Result<u32, PinError> {
    u32::try_from(number).map_err(|_| ODD_ROW)
}

fn narrow(number: u32) -> Result<i16, PinError> {
    i16::try_from(number).map_err(|_| ODD_ROW)
}

/// A step as the columns that it fills. What it leaves empty keeps its value.
#[derive(Default)]
struct Columns<'a> {
    state: &'static str,
    round: Option<i64>,
    tries: Option<i16>,
    refusal: Option<&'static str>,
    left: Option<i16>,
    until: Option<At>,
    set_at: Option<At>,
    way: Option<String>,
    proof_id: Option<&'a str>,
    proof_at: Option<At>,
    proof: Option<&'a str>,
}

impl<'a> Columns<'a> {
    fn of(step: &'a Step) -> Result<Self, PinError> {
        let with_set = |state, set: &Set| Self {
            state,
            set_at: Some(At(set.at)),
            way: Some(set.way.write()),
            ..Self::default()
        };
        let only = |state| Self {
            state,
            ..Self::default()
        };
        Ok(match step {
            Step::Begun => only("begun"),
            Step::Counted(attempt) => Self {
                round: Some(attempt.round),
                tries: Some(narrow(attempt.tries)?),
                ..only("counted")
            },
            Step::TakenBack => only("taken_back"),
            Step::Right(set, named) => Self {
                proof_id: Some(named.id.as_str()),
                proof_at: Some(At(named.at)),
                ..with_set("right", set)
            },
            Step::Refused(refused) => Self {
                refusal: Some(refused.name()),
                left: match refused {
                    Refused::Wrong(left) => Some(narrow(*left)?),
                    _ => None,
                },
                until: match refused {
                    Refused::Wait(until) => Some(At(*until)),
                    _ => None,
                },
                ..only("done")
            },
            Step::Done(set, proof) => Self {
                proof: proof.as_deref(),
                ..with_set("done", set)
            },
        })
    }
}

/// Stores the first step of a call.
pub(crate) async fn insert(
    tx: &Tx<'_>,
    slot: Slot<'_>,
    head: &Head<'_>,
    step: &Step,
) -> Result<(), PinError> {
    let statement = tx
        .prepare_cached(
            "INSERT INTO pin.answer (call, key, request, party_id, channel, device, typed_at, \
             begun_at, state, round, try, refusal, refusal_left, refusal_until, pin_set, \
             pin_way, proof_id, proof_at, proof) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, \
             $10, $11, $12, $13, $14, $15, $16::text, $17, $18, $19)",
        )
        .await?;
    let columns = Columns::of(step)?;
    tx.execute(
        &statement,
        &[
            &slot.call.name(),
            &slot.key,
            &head.request.as_bytes().as_slice(),
            &head.party.write(),
            &head.channel.write(),
            &head.device.as_str(),
            &At(head.typed_at),
            &At(head.now),
            &columns.state,
            &columns.round,
            &columns.tries,
            &columns.refusal,
            &columns.left,
            &columns.until,
            &columns.set_at,
            &columns.way,
            &columns.proof_id,
            &columns.proof_at,
            &columns.proof,
        ],
    )
    .await?;
    Ok(())
}

/// Stores a further step. `matched` says whether the present PIN was right, where it was
/// compared.
pub(crate) async fn go_on(
    tx: &Tx<'_>,
    slot: Slot<'_>,
    step: &Step,
    matched: Option<bool>,
) -> Result<(), PinError> {
    let statement = tx
        .prepare_cached(
            "UPDATE pin.answer SET state = $3, matched = COALESCE($4, matched), \
             round = COALESCE($5, round), try = COALESCE($6, try), refusal = $7, \
             refusal_left = $8, refusal_until = $9, pin_set = COALESCE($10, pin_set), \
             pin_way = COALESCE($11::text, pin_way), proof_id = COALESCE($12, proof_id), \
             proof_at = COALESCE($13, proof_at), proof = $14 WHERE call = $1 AND key = $2",
        )
        .await?;
    let columns = Columns::of(step)?;
    let changed = tx
        .execute(
            &statement,
            &[
                &slot.call.name(),
                &slot.key,
                &columns.state,
                &matched,
                &columns.round,
                &columns.tries,
                &columns.refusal,
                &columns.left,
                &columns.until,
                &columns.set_at,
                &columns.way,
                &columns.proof_id,
                &columns.proof_at,
                &columns.proof,
            ],
        )
        .await?;
    if changed == 1 { Ok(()) } else { Err(ODD_ROW) }
}

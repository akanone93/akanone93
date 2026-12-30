// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What has ended: persons, sessions and keys (`IDN-054`). The engine reads the stream before
//! it authorises a movement, keeps what it names in the database, and the database refuses to
//! authorise a movement of which a confirmer has ended. A break of the stream is made up from
//! the position kept there. While nothing answers, a movement waits.

use kit_db::{Cause, Context, RowId, Tx, Work};
use kit_errors::codes::identity::Identity;
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, MovementId, PartyId, SessionId};

use crate::Engine;
use crate::engine::{Fault, row};
use crate::queries::{EndedOf, NoteEnds, Watch};

/// The most pages that one reading takes; more shows that the stream does not move on.
const PAGES: usize = 1000;

/// Something that has ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gone {
    /// Every session and key of a person: the access is blocked or closed.
    Person(PartyId),
    /// One session.
    Session(SessionId),
    /// One key of a phone, by its thumbprint.
    Key(kit_contract::Hash),
}

/// One end of the stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndedNote {
    /// What ended.
    pub gone: Gone,
    /// When.
    pub at: Instant,
}

/// A part of the stream. An entry may come again; none is left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndsPage {
    /// What ended.
    pub ended: Vec<EndedNote>,
    /// Where to go on.
    pub position: String,
    /// Whether there is more to read now.
    pub more: bool,
}

/// The stream did not answer, or not as it must.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoAnswer;

/// The stream of what has ended, as `identity.WatchEnded` gives it.
pub trait Ends: Send + Sync {
    /// What ended since this position, or in the last minutes for none.
    fn since<'a>(&'a self, after: Option<&'a str>) -> Work<'a, EndsPage, NoAnswer>;
}

/// The columns of the ends of a page.
#[derive(Default)]
struct Columns {
    kinds: Vec<String>,
    subjects: Vec<String>,
    sessions: Vec<Option<RowId>>,
    times: Vec<i64>,
}

impl Columns {
    fn of(ended: Vec<EndedNote>) -> Self {
        let mut columns = Self::default();
        for note in ended {
            let (kind, subject, session) = match note.gone {
                Gone::Person(party) => ("person", party.to_string(), None),
                Gone::Session(session) => ("session", String::new(), Some(row(session.to_bytes()))),
                Gone::Key(key) => ("key", key.as_str().to_owned(), None),
            };
            columns.kinds.push(kind.to_owned());
            columns.subjects.push(subject);
            columns.sessions.push(session);
            columns.times.push(note.at.unix_millis());
        }
        columns
    }
}

impl Engine {
    /// Reads what has ended since the position of the database and keeps it. False if the
    /// stream does not answer; the movement then waits.
    pub(crate) async fn learn_ends(&self, ctx: &mut Context) -> Result<bool, Fault> {
        let mut after: Option<String> = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<Watch>(())))
            .await?
            .map(|(position,)| position);
        for _ in 0..PAGES {
            let Ok(page) = self.parts.ends.since(after.as_deref()).await else {
                return Ok(false);
            };
            // A page that says there is more must move on.
            if page.more && after.as_deref() == Some(page.position.as_str()) {
                return Ok(false);
            }
            let columns = Columns::of(page.ended);
            let asked = (after.as_deref(), page.position.as_str());
            let boundary = Boundary::new("movement.LearnEnds", "store", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            ctx.transaction_boxed(Cause::job("movement.Resume"), |tx| {
                let columns = &columns;
                Box::pin(async move {
                    tx.optional::<NoteEnds>((
                        asked.0,
                        asked.1,
                        &columns.kinds,
                        &columns.subjects,
                        &columns.sessions,
                        &columns.times,
                    ))
                    .await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
            if !page.more {
                return Ok(true);
            }
            after = Some(page.position);
        }
        Ok(false)
    }

    /// Refuses a movement of which a confirmer has ended, and keeps one waiting about which
    /// nothing is known.
    pub(crate) async fn live(&self, tx: &mut Tx<'_>, id: MovementId) -> Result<(), Fault> {
        let found = tx.optional::<EndedOf>((row(id.to_bytes()),)).await?;
        let found = found.ok_or(Fault::Damaged("movement"))?.0;
        Err(match found.as_deref() {
            None => return Ok(()),
            Some("person") => Fault::Ended(Identity::ACCESS_BLOCKED.code()),
            Some("session") => Fault::Ended(Identity::SIGNED_OUT.code()),
            Some("key") => Fault::Ended(Identity::DEVICE_NOT_TRUSTED.code()),
            Some(_) => Fault::EndsUnknown,
        })
    }
}

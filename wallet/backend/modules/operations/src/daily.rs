// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Daily work: checklists, hand-over notes, announcements, declared links (`OPS-090` to
//! `OPS-092`, `OPS-017`) and the probe movement (`QLT-044`).

use core::future::Future;

use kit_class::Purpose;
use kit_contract::{Admitted, Code, Principal, Refusal, Wire};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{BusinessDate, Instant, PrivateTextId, StaffId};

use crate::fault::{DAMAGED, Fault, refusal};
use crate::module::OpsModule;
use crate::once::{Once, row};
use crate::peers::{Down, Peers};
use crate::queries::{
    AckNote, AddAnnouncement, AddChecklist, AddLinkOfStaff, AddNote, DayNotes, LinkConfirmed,
    ReadChecklist, ReadNote, ShownAnnouncements, TakeChecklistAlert, TakeProbe,
};
use crate::view::{staff_of, uuid};
use crate::{
    AcknowledgeShiftNoteRequest, AcknowledgeShiftNoteResponse, DeclareStaffLinkRequest,
    DeclareStaffLinkResponse, GetDayRequest, GetDayResponse, OpsAnnouncement, OpsDayPoint,
    OpsError, OpsShiftNote, PublishAnnouncementRequest, PublishAnnouncementResponse,
    SignChecklistRequest, SignChecklistResponse, WriteShiftNoteRequest, WriteShiftNoteResponse, op,
};

/// The settings and parts of the daily work.
pub trait Daily: Send + Sync {
    /// The points of the checklist of a role; empty where it has none.
    fn checklist(&self, role: &Code) -> Vec<Code>;

    /// The checklists whose time `ops.checklistDue` has passed.
    fn due_checklists(&self) -> Vec<(Code, BusinessDate)>;

    /// The business date now.
    fn today(&self) -> BusinessDate;

    /// Whether a note holds data of a customer.
    fn note_has_customer_data(
        &self,
        pass: &Principal,
        note: PrivateTextId,
    ) -> impl Future<Output = Result<bool, Down>> + Send;

    /// Encrypts with a key that stands in no database, bound to `row`.
    fn seal(&self, row: &[u8], plain: &[u8]) -> Vec<u8>;

    /// Decrypts what [`Self::seal`] made for the same `row`.
    fn open(&self, row: &[u8], sealed: &[u8]) -> Option<Vec<u8>>;

    /// Whether the environment is `live`.
    fn is_live(&self) -> bool;

    /// Sends one small marked transfer between the two technical wallets of the
    /// institution. It names no wallet and no amount: the module cannot choose either.
    fn probe(&self, key: &str) -> impl Future<Output = Result<(), Down>> + Send;
}

struct Publishing;

impl Purpose for Publishing {
    fn name(&self) -> &'static str {
        "ops.PublishAnnouncement"
    }
}

fn invalid(field: &'static str) -> Fault {
    Fault::General(GeneralError::InvalidRequest { field })
}

fn not_allowed() -> Fault {
    Fault::General(GeneralError::NotAllowed)
}

fn note_of(
    id: RowId,
    row: (String, String, String, String, Option<String>),
) -> Result<OpsShiftNote, Fault> {
    let (team, shift, note, author, by) = row;
    Ok(OpsShiftNote {
        note_id: uuid(*id.as_bytes())?,
        team: Code::parse(&team).map_err(|_| DAMAGED)?,
        shift: Code::parse(&shift).map_err(|_| DAMAGED)?,
        note: PrivateTextId::parse(&note).map_err(|_| DAMAGED)?,
        author: StaffId::parse(&author).map_err(|_| DAMAGED)?,
        acknowledged_by: by
            .map(|by| StaffId::parse(&by).map_err(|_| DAMAGED))
            .transpose()?,
    })
}

async fn keep<A: Wire>(tx: &mut Tx<'_>, once: &Once, answer: A) -> Result<A, Fault> {
    once.keep(tx, Some(&answer.write().to_string())).await?;
    Ok(answer)
}

impl<P: Peers> OpsModule<P> {
    async fn team(&self, principal: &Principal, person: StaffId) -> Result<Code, Fault> {
        let unit = self.peers.unit_of(principal, person).await?;
        unit.ok_or_else(not_allowed)
    }

    pub(crate) async fn checklist_sign(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SignChecklist>,
        request: SignChecklistRequest,
    ) -> Result<SignChecklistResponse, Fault> {
        let once = Once::of(&*self.peers, admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let role = self.role(principal, person).await?;
        let required = self.peers.checklist(&role);
        // Every point once, done or not done with a reason.
        let complete = !required.is_empty()
            && request.points.len() == required.len()
            && required
                .iter()
                .all(|code| request.points.iter().any(|p| &p.code == code))
            && request.points.iter().all(|p| {
                let result = p.result.as_str();
                result == "done"
                    || result
                        .strip_prefix("not_done:")
                        .is_some_and(|r| !r.is_empty())
            });
        if !complete {
            return Err(invalid("points"));
        }
        let points: Vec<String> = request.points.iter().map(|p| p.code.to_string()).collect();
        let results: Vec<String> = request
            .points
            .iter()
            .map(|p| p.result.to_string())
            .collect();
        let (date, signer) = (request.business_date.to_string(), person.to_string());
        let values = (role.as_str(), &*date, &*signer, &points[..], &results[..]);
        let changed = Fault::General(GeneralError::ChangedMeanwhile);
        let (at,) = tx.optional::<AddChecklist>(values).await?.ok_or(changed)?;
        let entry = self.entry(principal, "ops.SignChecklist", Some(&role));
        entry.subject(&date).write(tx).await?;
        let signed_at = Instant::from_unix_millis(at).map_err(|_| DAMAGED)?;
        keep(tx, &once, SignChecklistResponse { signed_at }).await
    }

    pub(crate) async fn note_write(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::WriteShiftNote>,
        request: WriteShiftNoteRequest,
    ) -> Result<WriteShiftNoteResponse, Fault> {
        let once = Once::of(&*self.peers, admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        if self.team(principal, person).await? != request.team {
            return Err(not_allowed());
        }
        if self
            .peers
            .note_has_customer_data(principal, request.note)
            .await?
        {
            return Err(Fault::Own(OpsError::NoteHasCustomerData));
        }
        let id = RowId::new(self.fresh());
        let (note, author) = (request.note.to_string(), person.to_string());
        let values = (
            id,
            request.team.as_str(),
            request.shift.as_str(),
            &*note,
            &*author,
        );
        tx.run::<AddNote>(values).await?;
        let entry = self.entry(principal, "ops.WriteShiftNote", None);
        entry.subject(&note).write(tx).await?;
        let found = tx.optional::<ReadNote>((id,)).await?.ok_or(DAMAGED)?;
        let answer = WriteShiftNoteResponse {
            note: note_of(id, found)?,
        };
        keep(tx, &once, answer).await
    }

    pub(crate) async fn note_acknowledge(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AcknowledgeShiftNote>,
        request: AcknowledgeShiftNoteRequest,
    ) -> Result<AcknowledgeShiftNoteResponse, Fault> {
        let once = Once::of(&*self.peers, admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let id = row(&request.note_id.to_string()).ok_or(DAMAGED)?;
        let found = tx.optional::<ReadNote>((id,)).await?;
        let found = found.ok_or(Fault::General(GeneralError::NotFound))?;
        let by = person.to_string();
        if found.3 == by || self.team(principal, person).await?.as_str() != found.0 {
            return Err(not_allowed());
        }
        // One person acknowledges; another one is told that it was done meanwhile.
        if found.4.as_ref().is_some_and(|first| first != &by) {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        if tx.run::<AckNote>((id, &by)).await? == 1 {
            let entry = self.entry(principal, "ops.AcknowledgeShiftNote", None);
            entry.subject(&found.2).write(tx).await?;
        }
        let found = tx.optional::<ReadNote>((id,)).await?.ok_or(DAMAGED)?;
        let answer = AcknowledgeShiftNoteResponse {
            note: note_of(id, found)?,
        };
        keep(tx, &once, answer).await
    }

    pub(crate) async fn announce(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PublishAnnouncement>,
        request: PublishAnnouncementRequest,
    ) -> Result<PublishAnnouncementResponse, Fault> {
        let once = Once::of(&*self.peers, admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let principal = admitted.principal();
        let person = staff_of(principal)?.to_string();
        let audience: Vec<String> = request.audience.iter().map(ToString::to_string).collect();
        if !(1..=20).contains(&audience.len()) || request.end_at <= request.start_at {
            return Err(invalid("audience"));
        }
        let id = RowId::new(self.fresh());
        let text = request.text.text().reveal_for(&Publishing).as_str();
        let sealed = self.peers.seal(id.as_bytes(), text.as_bytes());
        let values = (
            id,
            &audience[..],
            &sealed[..],
            request.start_at.unix_millis(),
            request.end_at.unix_millis(),
            request.must_acknowledge,
            &*person,
        );
        tx.run::<AddAnnouncement>(values).await?;
        let announcement_id = uuid(*id.as_bytes())?;
        let entry = self.entry(principal, "ops.PublishAnnouncement", None);
        entry.subject(&announcement_id).write(tx).await?;
        keep(tx, &once, PublishAnnouncementResponse { announcement_id }).await
    }

    pub(crate) async fn link_declare(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DeclareStaffLink>,
        request: DeclareStaffLinkRequest,
    ) -> Result<DeclareStaffLinkResponse, Fault> {
        let once = Once::of(&*self.peers, admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let principal = admitted.principal();
        let declarer = staff_of(principal)?.to_string();
        let unit = self.team(principal, request.person_id).await?;
        let id = RowId::new(self.fresh());
        let (person, party) = (request.person_id.to_string(), request.party_id.to_string());
        let kind = if request.own { "own" } else { "relative" };
        let values = (
            id,
            &*person,
            &*party,
            kind,
            unit.as_str(),
            request.from_at.unix_millis(),
            request.until_at.map(Instant::unix_millis),
            &*declarer,
        );
        tx.run::<AddLinkOfStaff>(values).await?;
        let confirmed = tx
            .optional::<LinkConfirmed>((&person, &party, kind))
            .await?;
        let (confirmed,) = confirmed.ok_or(DAMAGED)?;
        let link_id = uuid(*id.as_bytes())?;
        let entry = self.entry(principal, "ops.DeclareStaffLink", None);
        entry
            .subject(&person)
            .party(Some(request.party_id))
            .restricted("insider")
            .write(tx)
            .await?;
        let answer = DeclareStaffLinkResponse { link_id, confirmed };
        keep(tx, &once, answer).await
    }

    pub(crate) async fn day_get(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::GetDay>,
        request: GetDayRequest,
    ) -> Result<GetDayResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let role = self.role(principal, person).await?;
        let team = self.team(principal, person).await?;
        let date = request.business_date.unwrap_or_else(|| self.peers.today());
        let date = date.to_string();
        let (signed, notes, shown) = context
            .read_boxed(|rx| {
                let (role, team, date) = (role.clone(), team.clone(), date.clone());
                Box::pin(async move {
                    let signed = rx
                        .optional::<ReadChecklist>((role.as_str(), &*date))
                        .await?;
                    let notes = rx.all::<DayNotes>((team.as_str(),)).await?;
                    let shown = rx.all::<ShownAnnouncements>((role.as_str(),)).await?;
                    Ok::<_, Fault>((signed, notes, shown))
                })
            })
            .await?;
        let code = |text: &str| Code::parse(text).map_err(|_| DAMAGED);
        let points = if let Some((points, results)) = signed {
            points
                .iter()
                .zip(&results)
                .map(|(point, result)| {
                    Ok(OpsDayPoint {
                        code: code(point)?,
                        result: code(result)?,
                    })
                })
                .collect::<Result<_, Fault>>()?
        } else {
            let open = code("open")?;
            self.peers
                .checklist(&role)
                .into_iter()
                .map(|point| OpsDayPoint {
                    code: point,
                    result: open.clone(),
                })
                .collect()
        };
        let notes = notes
            .into_iter()
            .map(|(id, team, shift, note, author, by)| note_of(id, (team, shift, note, author, by)))
            .collect::<Result<_, _>>()?;
        let announcements = shown
            .into_iter()
            .map(|(id, sealed, must_acknowledge)| {
                let plain = self.peers.open(id.as_bytes(), &sealed).ok_or(DAMAGED)?;
                let text = String::from_utf8(plain).map_err(|_| DAMAGED)?;
                Ok(OpsAnnouncement {
                    announcement_id: uuid(*id.as_bytes())?,
                    text: kit_contract::PersonalNote::parse(text).map_err(|_| DAMAGED)?,
                    must_acknowledge,
                })
            })
            .collect::<Result<_, Fault>>()?;
        Ok(GetDayResponse {
            points,
            notes,
            announcements,
        })
    }

    /// Tells once of each checklist that is due and unsigned.
    pub(crate) async fn tell_unsigned(&self, context: &mut Context) -> Result<(), Fault> {
        for (role, date) in self.peers.due_checklists() {
            let date = date.to_string();
            let boundary = Boundary::new("ops.TellUnsigned", "store", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            let new = context
                .transaction_boxed(Cause::job("ops.Checklists"), |tx| {
                    let (role, date) = (role.clone(), date.clone());
                    Box::pin(async move {
                        let added = tx
                            .run::<TakeChecklistAlert>((role.as_str(), &*date))
                            .await?;
                        Ok::<_, Fault>(added)
                    })
                })
                .await?;
            if new == 1 {
                self.peers.raise("ops.checklistUnsigned", role.as_str());
            }
        }
        Ok(())
    }

    /// One probe for each minute in `live`, however many programs run.
    ///
    /// # Errors
    ///
    /// The probe was not taken, so this minute has none.
    pub async fn send_probe(&self, context: &mut Context) -> Result<(), Refusal<OpsError>> {
        self.probe(context).await.map_err(refusal)
    }

    async fn probe(&self, context: &mut Context) -> Result<(), Fault> {
        if !self.peers.is_live() {
            return Ok(());
        }
        let boundary = Boundary::new("ops.SendProbe", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let minute = context
            .transaction_boxed(Cause::job("ops.Probe"), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<TakeProbe>(()).await?) })
            })
            .await?;
        if let Some((minute,)) = minute {
            self.peers.probe(&format!("probe:{minute}")).await?;
        }
        Ok(())
    }
}

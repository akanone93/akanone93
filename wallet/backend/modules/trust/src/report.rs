// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Opening a report of fraud. The report, its stop and its steps are saved together; only
//! then are the other parts asked.

use core::time::Duration;
use kit_flow::{Boundary, Moment};
use std::sync::Arc;

use kit_class::Purpose;
use kit_contract::{Admitted, PersonalNote, Principal};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_ids::{Instant, MovementId, PartyId};
use serde_json::{Value, json};
use tokio::task::JoinSet;
use tokio::time::timeout;

use crate::fault::Fault;
use crate::module::{TrustModule, row};
use crate::once::Once;
use crate::ports::Ports;
use crate::queries::{
    InsertFact, InsertPayments, InsertReport, InsertReportSteps, JoinReports, LockReceiver, Now,
    ReportByRequest,
};
use crate::report_keep::{Keep, ask_keep};
use crate::report_plan::{WHOLE, step, steps, stops};
use crate::report_ports::{PaymentFacts, Receiver, ReportSettings};
use crate::report_view::report_id;
use crate::steps::Which;
use crate::stop::{NewStop, count_source, hex, hold, save};
use crate::tell::tell;
use crate::{
    ReportForRequest, ReportForResponse, ReportFraudRequest, ReportFraudResponse, TrustAnswer,
    TrustError, TrustEvent, TrustFraudReported, TrustReport, TrustReportKind, TrustStopBy, op,
};

const REPORT: &str = "trust.ReportFraud";
const REPORT_FOR: &str = "trust.ReportFor";

/// How long the steps of a report are waited for before the sweep takes them over; each is
/// sent at once, within the 2 s of `TRS-051`.
pub(crate) const AT_ONCE: Duration = Duration::from_millis(1500);

struct Sealing;

impl Purpose for Sealing {
    fn name(&self) -> &'static str {
        "keep_report"
    }
}

/// A payment that the caller may report, with what `movement` knows of it.
pub(crate) type Payment = (RowId, PaymentFacts);

/// A report that is to be saved.
pub(crate) struct NewReport {
    pub(crate) request: String,
    pub(crate) party: PartyId,
    pub(crate) reported_by: RowId,
    pub(crate) entered_by: &'static str,
    pub(crate) proved: bool,
    pub(crate) kind: TrustReportKind,
    pub(crate) payments: Vec<Payment>,
    pub(crate) sealed: Option<Vec<u8>>,
    pub(crate) stop: Option<NewStop>,
    /// For a stop by staff: the source and how many it may ask in an hour (`TRS-081`).
    pub(crate) source: Option<(Vec<u8>, u32)>,
    pub(crate) deadline: i64,
    /// The person asked to keep what is still at the receiver.
    pub(crate) keep: Keep,
}

/// What was saved: the report, and whether a stop is to be run.
#[derive(Clone, Copy)]
struct Saved {
    id: RowId,
    stopping: bool,
    flooded: bool,
}

/// Takes the lock of every receiver, in one order, so that two reports at the same moment see
/// each other.
pub(crate) async fn lock_receivers(tx: &mut Tx<'_>, macs: &[Vec<u8>]) -> Result<(), Fault> {
    let mut names: Vec<String> = macs.iter().map(|mac| hex(mac)).collect();
    names.sort_unstable();
    names.dedup();
    for name in &names {
        tx.optional::<LockReceiver>((name,)).await?;
    }
    Ok(())
}

fn receiver_mac(keys: &crate::Keys, receiver: Option<&Receiver>) -> Option<Vec<u8>> {
    match receiver? {
        Receiver::Inside { party, .. } => Some(keys.mac("receiver", &[&party.to_bytes()])),
        Receiver::Outside(account) => Some(keys.mac("receiver_outside", &[account.as_bytes()])),
    }
}

/// Saves payments of an open report; a payment that another report names refuses all.
pub(crate) async fn keep_payments(
    tx: &mut Tx<'_>,
    keys: &crate::Keys,
    (report, party): (RowId, PartyId),
    payments: &[Payment],
) -> Result<(), Fault> {
    if payments.is_empty() {
        return Ok(());
    }
    let macs: Vec<Vec<u8>> = payments
        .iter()
        .filter_map(|p| receiver_mac(keys, p.1.receiver.as_ref()))
        .collect();
    lock_receivers(tx, &macs).await?;
    let id = |bytes: [u8; 16]| format!("{:032x}", u128::from_be_bytes(bytes));
    let rows: Vec<Value> = payments
        .iter()
        .map(|(movement, facts)| {
            let receiver = facts.receiver.as_ref();
            let (payee, wallet, person, first) = match receiver {
                Some(Receiver::Inside {
                    party,
                    wallet,
                    person,
                    first,
                }) => {
                    let wallet = id(wallet.to_bytes());
                    (Some(id(party.to_bytes())), Some(wallet), *person, *first)
                }
                _ => (None, None, false, false),
            };
            json!({
                "movement": id(*movement.as_bytes()),
                "amount": facts.amount.minor_units(),
                "currency": facts.amount.currency().code(),
                "made_at": facts.made_at.to_string(),
                "outside": matches!(receiver, Some(Receiver::Outside(_))),
                "receiver": receiver_mac(keys, receiver).map(|mac| hex(&mac)),
                "payee": payee,
                "completed_at": facts.completed_at.map(|at| at.to_string()),
                "wallet": wallet,
                "person": person,
                "first": first,
            })
        })
        .collect();
    let rows = Value::from(rows).to_string();
    let party = row(party.to_bytes());
    let kept = tx.run::<InsertPayments>((report, party, &rows)).await?;
    if usize::try_from(kept).ok() != Some(payments.len()) {
        return Err(TrustError::AlreadyReported.into());
    }
    Ok(())
}

pub(crate) async fn keep_steps(tx: &mut Tx<'_>, id: RowId, steps: &[Value]) -> Result<(), Fault> {
    let steps = Value::from(steps.to_vec()).to_string();
    tx.run::<InsertReportSteps>((id, &steps)).await?;
    Ok(())
}

/// The report and all its parts, in one transaction. The same request finds its report again.
async fn create(tx: &mut Tx<'_>, keys: &crate::Keys, new: &NewReport) -> Result<Saved, Fault> {
    let party = row(new.party.to_bytes());
    // Reports of one party are taken one after the other.
    hold(tx, party).await?;
    if let Some((id,)) = tx.optional::<ReportByRequest>((&new.request,)).await? {
        return Ok(Saved {
            id,
            stopping: new.stop.is_some(),
            flooded: false,
        });
    }
    let kind = new.kind.code();
    let by = (new.reported_by, new.entered_by, new.proved);
    let params = (&*new.request, party, by.0, by.1, by.2, kind, new.deadline);
    let (id,) = tx
        .optional::<InsertReport>(params)
        .await?
        .ok_or(Fault::Damaged("report"))?;
    keep_payments(tx, keys, (id, new.party), &new.payments).await?;
    if let Some(sealed) = &new.sealed {
        tx.optional::<InsertFact>((id, &new.request, sealed))
            .await?;
    }
    let mut all = steps(new.kind, &new.payments, new.proved);
    let mut saved = Saved {
        id,
        stopping: false,
        flooded: false,
    };
    if let Some(stop) = &new.stop {
        let counted = match &new.source {
            Some((mac, most)) => count_source(tx, mac, *most).await,
            None => Ok(()),
        };
        match counted {
            Ok(()) => {
                save(tx, new.party, stop).await?;
                saved.stopping = true;
                all.push(step("stop", &WHOLE, "repeating", None));
            }
            // The report is taken all the same; the stop is refused and said so.
            Err(Fault::Own(TrustError::HelperRefused)) => {
                saved.flooded = true;
                all.push(step("stop", &WHOLE, "not_possible", Some("too_many_stops")));
            }
            Err(fault) => return Err(fault),
        }
    }
    keep_steps(tx, id, &all).await?;
    ask_keep(tx, id, &new.payments, &new.keep).await?;
    tx.run::<JoinReports>((id,)).await?;
    opened(tx, id, new).await?;
    Ok(saved)
}

async fn opened(tx: &mut Tx<'_>, id: RowId, new: &NewReport) -> Result<(), Fault> {
    let movements = new
        .payments
        .iter()
        .map(|p| MovementId::from_bytes(*p.0.as_bytes()).map_err(|_| Fault::Damaged("movement")));
    let payee = new.payments.iter().find_map(|p| match p.1.receiver {
        Some(Receiver::Inside { party, .. }) => Some(party),
        _ => None,
    });
    let event = TrustEvent::FraudReported(TrustFraudReported {
        report_id: report_id(id)?,
        party_id: new.party,
        kind: new.kind,
        movement_ids: movements.collect::<Result<_, _>>()?,
        payee_party_id: payee,
    });
    tell(tx, new.party, event).await
}

impl<P: Ports> TrustModule<P> {
    pub(crate) async fn report_settings(&self) -> ReportSettings {
        let settings = self.ask(self.ports.report_settings()).await;
        settings.unwrap_or_default()
    }

    async fn now(&self, ctx: &mut Context) -> Result<Instant, Fault> {
        ctx.read_boxed(|rx| {
            Box::pin(async move {
                let now = rx.optional::<Now>(()).await?;
                Ok::<_, Fault>(now.map(|(At(now),)| now))
            })
        })
        .await?
        .ok_or(Fault::Damaged("time"))
    }

    /// The payments of the party, asked beside each other. One of somebody else is as if it
    /// did not exist; one of the future, too old or already returned cannot be reported.
    pub(crate) async fn payments_of(
        &self,
        ctx: &mut Context,
        party: PartyId,
        movements: &[MovementId],
    ) -> Result<Vec<Payment>, Fault> {
        let mut wanted: Vec<[u8; 16]> = movements.iter().map(|m| m.to_bytes()).collect();
        wanted.sort_unstable();
        wanted.dedup();
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        let mut calls = JoinSet::new();
        for bytes in wanted {
            let id = MovementId::from_bytes(bytes).map_err(|_| Fault::invalid("movementIds"))?;
            let ports = Arc::clone(&self.ports);
            let limit = self.timing.question;
            calls.spawn(P::beside(async move {
                let found = timeout(limit, ports.payment(id)).await;
                (bytes, found.ok().flatten())
            }));
        }
        let mut found = Vec::new();
        while let Some(call) = calls.join_next().await {
            let (bytes, facts) = call.map_err(|_| Fault::unanswered())?;
            let facts = facts.ok_or_else(Fault::unanswered)?;
            let facts = facts.filter(|facts| facts.payer == party);
            found.push((row(bytes), facts.ok_or_else(Fault::not_found)?));
        }
        found.sort_unstable_by_key(|p| *p.0.as_bytes());
        let now = self.now(ctx).await?.unix_millis();
        let window = self.report_settings().await.window.as_millis();
        let window = i64::try_from(window).map_err(|_| Fault::Damaged("window"))?;
        let since = now.saturating_sub(window);
        let possible = |facts: &PaymentFacts| {
            let made = facts.made_at.unix_millis();
            !facts.returned && made <= now && made >= since && facts.amount.minor_units() > 0
        };
        if found.iter().any(|p| !possible(&p.1)) {
            return Err(TrustError::ReportNotPossible.into());
        }
        Ok(found)
    }

    /// The answers and the note, sealed; nothing where there is neither.
    pub(crate) fn seal(
        &self,
        request: &str,
        answers: &[TrustAnswer],
        note: Option<&PersonalNote>,
    ) -> Result<Option<Vec<u8>>, Fault> {
        if answers.is_empty() && note.is_none() {
            return Ok(None);
        }
        let mut lines: Vec<String> = answers
            .iter()
            .map(|a| format!("{}={}", a.question.as_str(), a.answer.as_str()))
            .collect();
        lines.extend(note.map(|n| n.text().reveal_for(&Sealing).clone()));
        let sealed = self.keys.seal(request, &lines.join("\n"));
        sealed.map(Some).ok_or(Fault::Damaged("seal"))
    }

    /// The stop of a report of this kind, where it has one.
    async fn report_stop(
        &self,
        principal: &Principal,
        by: TrustStopBy,
        kind: TrustReportKind,
    ) -> (Option<NewStop>, u32) {
        let settings = self.settings().await.unwrap_or_default();
        let stop = stops(kind)
            .map(|reason| Self::new_stop(principal, by, Some(reason), settings.undo_time));
        (stop, settings.stops_per_network)
    }

    /// Saves the report and then asks the parts.
    async fn open(&self, ctx: &mut Context, new: NewReport) -> Result<TrustReport, Fault> {
        if new.kind == TrustReportKind::SuspiciousContact && !new.payments.is_empty() {
            return Err(Fault::invalid("movementIds"));
        }
        let operation = if new.entered_by == "staff" {
            REPORT_FOR
        } else {
            REPORT
        };
        let keys = Arc::clone(&self.keys);
        self.boundaries.step_boundary(Boundary::new(
            "trust.report",
            "open 1",
            Moment::BeforeChange,
        ));
        let saved = ctx
            .transaction_boxed(Cause::operation(operation), |tx| {
                let (keys, new) = (&keys, &new);
                Box::pin(async move { create(tx, keys, new).await })
            })
            .await?;
        if saved.flooded {
            self.report("staff").await;
        }
        if saved.stopping {
            let which = Which::Party(row(new.party.to_bytes()));
            let limit = self.timing.step.min(AT_ONCE);
            self.run_steps(ctx, which, limit).await?;
        }
        let limit = self.timing.step.min(AT_ONCE);
        self.run_report_steps(ctx, Some(saved.id), limit).await?;
        self.report_now(ctx, saved.id).await
    }

    pub(crate) async fn report_own(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReportFraud>,
        request: ReportFraudRequest,
    ) -> Result<ReportFraudResponse, Fault> {
        let principal = admitted.principal();
        let (party, by) = self.whose(principal, None).await?;
        let once = Once::of(&self.keys, admitted, &request, &party.to_string())?;
        if let Some(first) = self.claim(ctx, &once, REPORT).await? {
            return Ok(first);
        }
        let done = async {
            let name = once.name();
            let keep = self.keep_wanted(admitted, &request, request.keep_amount);
            let keep = keep.await?;
            let (stop, _) = self.report_stop(principal, by, request.kind).await;
            let person = principal.party().unwrap_or(party);
            let new = NewReport {
                sealed: self.seal(&name, &request.answers, request.note.as_ref())?,
                request: name,
                party,
                reported_by: row(person.to_bytes()),
                entered_by: if by == TrustStopBy::Company {
                    "company"
                } else {
                    "person"
                },
                proved: true,
                kind: request.kind,
                payments: self.payments_of(ctx, party, &request.movement_ids).await?,
                stop,
                source: None,
                deadline: seconds(self.report_settings().await.deadline)?,
                keep,
            };
            let report = self.open(ctx, new).await?;
            Ok(ReportFraudResponse { report })
        }
        .await;
        self.finish(ctx, &once, REPORT, done).await
    }

    /// `TRS-060`: staff report for a caller. Without the proof of the caller only the stop
    /// and a report without payments are taken; never for themselves or a relative.
    pub(crate) async fn report_for_caller(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReportFor>,
        request: ReportForRequest,
    ) -> Result<ReportForResponse, Fault> {
        let principal = admitted.principal();
        let staff = principal.staff_id().ok_or_else(Fault::not_found)?;
        let party = request.party_id;
        self.not_related(staff, party, &[]).await?;
        // The key is of the staff member: the same key for another caller is another content.
        let once = Once::of(&self.keys, admitted, &request, &staff.to_string())?;
        if let Some(first) = self.claim(ctx, &once, REPORT_FOR).await? {
            return Ok(first);
        }
        let done = async {
            let proved = self.ask(self.ports.caller_proved(staff, party)).await == Some(true);
            if !proved && !request.movement_ids.is_empty() {
                return Err(TrustError::ReportNotPossible.into());
            }
            let payments = self.payments_of(ctx, party, &request.movement_ids).await?;
            let payees: Vec<PartyId> = payments
                .iter()
                .filter_map(|p| match p.1.receiver {
                    Some(Receiver::Inside { party, .. }) => Some(party),
                    _ => None,
                })
                .collect();
            self.not_related(staff, party, &payees).await?;
            let name = once.name();
            let by = TrustStopBy::Staff;
            let (stop, most) = self.report_stop(principal, by, request.kind).await;
            let source = format!("staff:{staff}");
            let mac = self.keys.mac("source", &[source.as_bytes()]);
            let new = NewReport {
                sealed: self.seal(&name, &request.answers, request.note.as_ref())?,
                request: name,
                party,
                reported_by: row(staff.to_bytes()),
                entered_by: "staff",
                proved,
                kind: request.kind,
                payments,
                stop,
                source: Some((mac, most)),
                deadline: seconds(self.report_settings().await.deadline)?,
                keep: Keep::No,
            };
            let report = self.open(ctx, new).await?;
            Ok(ReportForResponse { report })
        }
        .await;
        self.finish(ctx, &once, REPORT_FOR, done).await
    }
}

pub(crate) fn seconds(time: Duration) -> Result<i64, Fault> {
    i64::try_from(time.as_secs()).map_err(|_| Fault::Damaged("time"))
}

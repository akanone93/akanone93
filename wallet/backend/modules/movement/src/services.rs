// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A payment that waits for a service (MOV-100 to MOV-107). The module asks for the quote
//! through its handle while it serves the person, the person submits it, and the money stays
//! reserved until the module reports what it has given. The report is stored in the
//! transaction of the call; the job books it.

use std::sync::{Arc, PoisonError};

use kit_contract::{Admitted, EntityRef, Module};
use kit_db::{Cause, Context, Digest, ProofClass, RowId, Tx, Work};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, PartnerId, PartyId, WalletId};
use kit_money::{Currency, Money};
use wallets::provider::{CaptureHoldRequest, FirstThenBook, ProviderRelease, ReleaseHoldRequest};

use crate::booking::{Act, RELEASE, Stopped, part_key};
use crate::content::is_name;
use crate::engine::{Customer, Fault, Receiver, row};
use crate::events_out::publish_ended;
use crate::journal::{definition_of, lines};
use crate::ports::{ServiceRules, WalletFacts};
use crate::process::step;
use crate::queries::{BookReport, LockMovement, NoteReport, Served as ServedDue, Unbooked};
use crate::stored::{Served, Stored, load, share};
use crate::submit::key_of;
use crate::taxes::cut;
use crate::{
    Engine, MovementEndpoint, MovementEndpointKind, MovementError, MovementResult,
    MovementStanding, MovementState, NoAnswer, QuoteRequest, QuoteResponse, ReportResultRequest,
    ReportResultResponse, op,
};

/// The modules that own services, as the operation of their reports names them.
const OWNERS: [Module; 4] = [
    Module::Accounts,
    Module::Cards,
    Module::Lending,
    Module::Savings,
];
/// The longest name of a partner that is shown.
const NAME: usize = 20;

/// Why the engine asks the module that owns a service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// The payer wants to cancel (MOV-107).
    Cancellation,
    /// The service has lasted its lifetime (MOV-106).
    Lifetime,
}

/// The port of a module that owns a service. It answers only with `movement.ReportResult`,
/// and reports `released` only when the service was not and will not be given.
pub trait Service: Send + Sync {
    /// Asks the module about one of its movements.
    fn ask(&self, movement: MovementId, why: Asked) -> Work<'_, (), NoAnswer>;
}

/// The engine as one module that owns services uses it. The composing program makes it once
/// for each such module and gives it to that module only.
#[derive(Clone)]
pub struct ServiceHandle {
    engine: Engine,
    module: Module,
}

/// One report that is not booked yet.
#[derive(Clone, Copy)]
struct Report {
    seq: i32,
    released: bool,
    amount: i64,
    closing: bool,
    before: i64,
}

impl Engine {
    /// The handle of a module that owns services. Nothing for another module, and nothing a
    /// second time.
    #[must_use]
    pub fn service(&self, module: Module, port: Arc<dyn Service>) -> Option<ServiceHandle> {
        let place = OWNERS.iter().position(|owner| *owner == module)?;
        self.services.get(place)?.set(port).ok()?;
        Some(ServiceHandle {
            engine: self.clone(),
            module,
        })
    }

    pub(crate) async fn ask_module(
        &self,
        id: MovementId,
        served: &Served,
        why: Asked,
    ) -> Result<(), Fault> {
        let place = OWNERS
            .iter()
            .position(|owner| owner.name() == served.module);
        let port = place.and_then(|place| self.services.get(place)?.get());
        let answered = match port {
            Some(port) => port.ask(id, why).await.is_ok(),
            None => false,
        };
        if answered {
            Ok(())
        } else {
            Err(Fault::Unsettled(id, Box::new(Fault::Unresolved)))
        }
    }

    /// The row of the destination and what the register says of it for this module.
    pub(crate) fn service_rules(
        &self,
        module: &str,
        movement_type: &str,
        destination: &MovementEndpoint,
        currency: Currency,
    ) -> Result<(RowId, ServiceRules), Fault> {
        let bad = || Fault::invalid("destination");
        let other = destination.account_id.is_some() || destination.account_code.is_some();
        if destination.kind != MovementEndpointKind::Partner || other {
            return Err(bad());
        }
        let reference = destination.reference.as_ref().ok_or_else(bad)?;
        let partner = PartnerId::parse(&reference.to_string()).map_err(|_| bad())?;
        let found = self.payee_of_service(module, movement_type, partner, currency)?;
        Ok((row(partner.to_bytes()), found))
    }

    fn payee_of_service(
        &self,
        module: &str,
        movement_type: &str,
        partner: PartnerId,
        currency: Currency,
    ) -> Result<ServiceRules, Fault> {
        let mut found = self
            .parts
            .configuration
            .service(module, movement_type, &partner.to_string(), currency)
            .filter(|rules| rules.lifetime_ms > 0 && rules.most_captures > 0)
            .ok_or(MovementError::DestinationNotUsable)?;
        if found.name.chars().count() > NAME {
            found.name = found.name.chars().take(NAME).chain(['*']).collect();
        }
        if !is_name(&found.name) || !is_name(&found.account) {
            return Err(Fault::Damaged("name"));
        }
        Ok(found)
    }

    /// The source of the payer and the partner as the receiver.
    pub(crate) async fn service_ends(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        source: WalletId,
        payee: &ServiceRules,
    ) -> Result<(Money, WalletFacts, Receiver), Fault> {
        let available = self.held(tx, party, source, true).await?;
        let from = self.parts.directory.wallet(tx, source).await?;
        let from = from.ok_or(MovementError::SourceNotUsable)?;
        let to = Receiver {
            owner: party,
            account: payee.account.clone(),
            name: payee.name.clone(),
            counterparty: payee.account.clone(),
            limits: None,
        };
        Ok((available, from, to))
    }

    /// As [`Self::service_ends`], for a stored movement.
    pub(crate) async fn served_ends(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        served: &Served,
    ) -> Result<(Money, WalletFacts, Receiver), Fault> {
        let partner = PartnerId::from_bytes(*stored.destination.as_bytes());
        let partner = partner.map_err(|_| Fault::Damaged("partner"))?;
        let payee = self.payee_of_service(
            &served.module,
            stored.movement.movement_type.as_str(),
            partner,
            stored.movement.amount.currency(),
        )?;
        self.service_ends(tx, stored.party, stored.source, &payee)
            .await
    }

    /// Books what the module has reported, one report after the other, and at the end of the
    /// lifetime asks the module, prolongs the hold and tells staff (MOV-106).
    pub(crate) async fn serve(
        &self,
        ctx: &mut Context,
        stored: &Stored,
        deadline_ms: i64,
    ) -> Result<(), Fault> {
        let id = stored.movement.movement_id;
        while let Some(report) = self.next_report(ctx, id).await? {
            self.book_part(ctx, stored, report).await?;
        }
        let Some((now, _)) = self.where_is(ctx, id).await? else {
            return Ok(());
        };
        let open = now.movement.state == MovementState::Authorised;
        let Some(served) = now.service.as_ref() else {
            return Ok(());
        };
        if !open || self.now() < deadline_ms {
            return Ok(());
        }
        self.warn(ctx, id, "deadline").await?;
        let asked = self.ask_module(id, served, Asked::Lifetime).await;
        // The hold never ends by time, so silence of the module stops no prolongation.
        self.prolong(ctx, &now, deadline_ms, Some(served.lifetime_ms))
            .await?;
        asked
    }

    pub(crate) async fn serve_due(&self, ctx: &mut Context, page: u16) -> Result<(), Fault> {
        let (mut after, mut last, mut first) = (i64::MIN, row([0; 16]), None);
        loop {
            let asked = (self.now(), i64::from(page.max(1)), after, last);
            let due = ctx
                .read_boxed(|rx| Box::pin(rx.all::<ServedDue>(asked)))
                .await?;
            let Some(&(id, created)) = due.last() else {
                break;
            };
            (after, last) = (created, id);
            for (id, _) in due {
                let id = MovementId::from_bytes(*id.as_bytes());
                let done = match id {
                    Ok(id) => Box::pin(self.onward(ctx, id)).await,
                    Err(_) => Err(Fault::Damaged("movement")),
                };
                first = first.or(done.err());
            }
        }
        first.map_or(Ok(()), Err)
    }

    async fn next_report(
        &self,
        ctx: &mut Context,
        id: MovementId,
    ) -> Result<Option<Report>, Fault> {
        let asked = (row(id.to_bytes()),);
        let found = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<Unbooked>(asked)))
            .await?;
        Ok(
            found.map(|(seq, released, amount, closing, before)| Report {
                seq,
                released,
                amount,
                closing,
                before,
            }),
        )
    }

    /// The first part of the booking of one report: it is booked once, and the last report
    /// gives the movement its end. False if it is booked already.
    pub(crate) async fn served(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        seq: i32,
        end: Option<MovementState>,
    ) -> Result<bool, Fault> {
        tx.lock::<LockMovement>(&[row(id.to_bytes())]).await?;
        let first = tx.optional::<BookReport>((row(id.to_bytes()), seq)).await?;
        if first != Some((true,)) {
            return Ok(false);
        }
        self.point()?;
        if let Some(to) = end {
            step(tx, id, (MovementState::Authorised, to), None, self.now()).await?;
            self.point()?;
            if to == MovementState::Cancelled {
                self.parts.pricing.release_limits(tx, id).await?;
            } else {
                self.parts.pricing.confirm_limits(tx, id).await?;
            }
            self.point()?;
        }
        Ok(true)
    }

    /// The event of a movement whose service was released as a whole.
    pub(crate) async fn released(&self, tx: &mut Tx<'_>, id: MovementId) -> Result<(), Fault> {
        let done = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        // The event names a person who ended it; the module reports for the payer.
        let by = EntityRef::parse(&done.party.to_string());
        let by = by.map_err(|_| Fault::Damaged("party"))?;
        publish_ended(tx, &done, Some(by)).await?;
        self.point()
    }

    /// Captures the part of one report with its share of the charges, or gives the rest back.
    async fn book_part(
        &self,
        ctx: &mut Context,
        stored: &Stored,
        report: Report,
    ) -> Result<(), Fault> {
        let id = stored.movement.movement_id;
        let hold_id = stored.movement.hold_id.ok_or(Fault::Damaged("hold"))?;
        let end = report
            .closing
            .then_some(if report.released && report.before == 0 {
                MovementState::Cancelled
            } else {
                MovementState::Completed
            });
        let act = Act::Served {
            seq: report.seq,
            end,
        };
        let booking = self.booking(
            id,
            act,
            (ProofClass::Person, Digest::new(stored.approval_hash)),
        );
        let provider = &self.parts.provider;
        let done = if report.released {
            let request = ReleaseHoldRequest {
                hold_id,
                part: ProviderRelease::All(true),
            };
            let admitted = self.call_of(stored, None, Vec::new(), RELEASE)?;
            let released = provider.release_hold_after(ctx, &admitted, request, &booking, &booking);
            released.await.map(|_| ())
        } else {
            let part = portion(stored, report)?;
            let request = CaptureHoldRequest {
                hold_id,
                movement_id: id,
                r#type: stored.movement.movement_type.clone(),
                lines: lines(definition_of(stored)?, &part, None)?,
                release_rest: report.closing,
            };
            let seq = u16::try_from(report.seq).map_err(|_| Fault::Damaged("report"))?;
            let admitted = self.call_keyed(stored, None, Vec::new(), part_key(id, seq)?)?;
            let captured = provider.capture_hold_after(ctx, &admitted, request, &booking, &booking);
            captured.await.map(|_| ())
        };
        let Err(halt) = done else {
            return Ok(());
        };
        let stopped = booking.stopped.into_inner();
        match (stopped.unwrap_or_else(PoisonError::into_inner), halt.pass()) {
            (Some(Stopped::Closed), _) => Ok(()),
            (Some(Stopped::Failed(fault)), _) => Err(*fault),
            (_, kit_contract::Halted::Refused(refused)) => Err(Fault::Booking(Box::new(refused))),
            (_, kit_contract::Halted::Unknown(_)) => Err(Fault::Unresolved),
        }
    }
}

/// The movement as far as one captured part of it goes: the part, and the share of each
/// charge that all parts up to here carry less what the earlier ones have booked, so that the
/// whole amount carries exactly the whole charge.
fn portion(stored: &Stored, report: Report) -> Result<Stored, Fault> {
    let whole = stored.movement.amount;
    let through = report
        .before
        .checked_add(report.amount)
        .ok_or(Fault::Damaged("report"))?;
    let of = |charge: Money| -> Result<Money, Fault> {
        let after = share(charge, through, whole.minor_units())?;
        Ok(after.checked_sub(share(charge, report.before, whole.minor_units())?)?)
    };
    let mut part = stored.clone();
    part.fee = of(stored.fee)?;
    part.tax = of(stored.tax)?;
    let first = share(stored.tax, report.before, whole.minor_units())?.minor_units();
    let last = part.tax.minor_units().checked_add(first);
    part.taxes = cut(&stored.taxes, first, last.ok_or(Fault::Damaged("tax"))?)?;
    let amount = Money::new(whole.currency(), report.amount);
    part.movement.amount = amount;
    part.movement.received = amount;
    part.movement.total = Some(amount.checked_add(part.fee)?.checked_add(part.tax)?);
    Ok(part)
}

impl ServiceHandle {
    /// `movement.Quote` for a service of this module, while it serves the person: the call is
    /// the person's, and only they can submit the quote (MOV-003).
    ///
    /// # Errors
    /// As [`Engine::quote`]; `TypeNotAvailable` without `service_step` or for a type that is
    /// not built, and `DestinationNotUsable` for a payee that this module may not charge for.
    pub async fn quote(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Quote>,
        request: QuoteRequest,
    ) -> Result<QuoteResponse, Fault> {
        let customer = Customer::of(admitted)?;
        if request.mandate.is_some() {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let asker = customer.asker();
        let (asker, request) = (&asker, &request);
        let (engine, module) = (&self.engine, self.module.name());
        self.engine.boundaries.step_boundary(Boundary::new(
            "movement.Quote",
            "quote",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("movement.Quote"), |tx| {
            Box::pin(engine.quote_in(tx, asker, request, Some(module)))
        })
        .await
    }

    /// `movement.ReportResult` of this module: `captured` of a part of the amount, final or
    /// not, or `released` of the whole rest. The charges follow the amount. A repeat of the
    /// key has no second effect.
    ///
    /// # Errors
    /// `NotFound` for a movement of another module, `NotAllowed` once nothing waits,
    /// `KeyReused`, `TypeNotAvailable` for a caller that is not this module, and a malformed
    /// request, among them an amount above the rest.
    pub async fn report(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ReportResult>,
        request: ReportResultRequest,
    ) -> Result<ReportResultResponse, Fault> {
        if admitted.principal().calling_module() != Some(self.module) {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let released = match request.result {
            MovementResult::Captured => false,
            MovementResult::Released => true,
            _ => return Err(Fault::invalid("result")),
        };
        if request.statement.is_some() || request.network_ref.is_some() {
            return Err(Fault::invalid("statement"));
        }
        let key = key_of(admitted.key())?;
        let id = request.movement_id;
        let missing = || Fault::General(GeneralError::NotFound);
        let stored = load(tx, id).await?.ok_or_else(missing)?;
        let amount = request.amount.ok_or(Fault::invalid("amount"))?;
        if amount.currency() != stored.movement.amount.currency() {
            return Err(Fault::invalid("amount"));
        }
        let asked = (
            row(id.to_bytes()),
            self.module.name(),
            key,
            released,
            amount.minor_units(),
            request.last,
        );
        let noted = tx.optional::<NoteReport>(asked).await?;
        match noted.as_ref().map(|(answer,)| answer.as_str()) {
            Some("stored" | "known") => {}
            Some("foreign") => return Err(missing()),
            Some("closed") => return Err(Fault::General(GeneralError::NotAllowed)),
            Some("reused") => return Err(Fault::General(GeneralError::KeyReused)),
            Some("amount") => return Err(Fault::invalid("amount")),
            _ => return Err(Fault::Damaged("report")),
        }
        Ok(ReportResultResponse {
            standing: MovementStanding {
                movement_id: id,
                state: stored.movement.state,
                outcome: stored.movement.outcome,
                reason: stored.movement.reason,
            },
        })
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The choice for first payments (`TRS-030`, `TRS-036`) and the view of the protections.

use core::time::Duration;
use kit_flow::{Boundary, Moment};

use kit_contract::{Admitted, Approval, Caller, Code};
use kit_db::{At, Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_ids::PartyId;

use crate::change::{Given, keep_proof, spend};
use crate::fault::Fault;
use crate::lift::permits_loosening;
use crate::module::{TrustModule, row};
use crate::once::Once;
use crate::ports::Ports;
use crate::queries::{BumpSend, ChoiceRow, EnsureChoice, LoosenChoice, Relations, SetChoice};
use crate::relations::relation_view;
use crate::stop::hold;
use crate::tell::tell;
use crate::view::coded;
use crate::{
    GetProtectionRequest, GetProtectionResponse, SetProtectionRequest, SetProtectionResponse,
    TrustError, TrustEvent, TrustFirstPayment, TrustProtectionChanged, TrustStopBy, op,
};

const SET: &str = "trust.SetProtection";

/// The longest waiting time of trust.md §9.
const LONGEST_WAIT: u64 = 72 * 3600;

/// A choice for first payments, with its waiting time in seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Choice {
    pub(crate) first: TrustFirstPayment,
    pub(crate) wait: i64,
}

impl Choice {
    const AT_ONCE: Self = Self {
        first: TrustFirstPayment::AtOnce,
        wait: 0,
    };

    fn read(first: &str, wait: i64) -> Result<Self, Fault> {
        let first = coded(TrustFirstPayment::ALL, TrustFirstPayment::code, first)?;
        Ok(Self { first, wait })
    }

    fn strictness(self) -> i64 {
        match self.first {
            TrustFirstPayment::Off => i64::MAX,
            TrustFirstPayment::Wait => self.wait,
            TrustFirstPayment::AtOnce => 0,
        }
    }

    pub(crate) fn duration(self) -> Result<Option<kit_contract::Duration>, Fault> {
        (self.first == TrustFirstPayment::Wait)
            .then(|| kit_contract::Duration::parse(&format!("{} s", self.wait)))
            .transpose()
            .map_err(|_| Fault::Damaged("wait"))
    }
}

fn seconds(text: &str) -> Option<u64> {
    let (number, unit) = text.split_once(' ')?;
    let each = match unit {
        "s" => 1,
        "min" => 60,
        "h" => 3600,
        "d" => 86_400,
        _ => return None,
    };
    number.parse::<u64>().ok()?.checked_mul(each)
}

fn wanted(request: &SetProtectionRequest) -> Result<Choice, Fault> {
    let bad = Fault::invalid("firstPaymentWait");
    let wait = match (request.first_payment, request.first_payment_wait.as_ref()) {
        (TrustFirstPayment::Wait, Some(text)) => seconds(text.as_str())
            .filter(|w| (1..=LONGEST_WAIT).contains(w))
            .and_then(|w| i64::try_from(w).ok())
            .ok_or(bad)?,
        (TrustFirstPayment::Wait, None) | (_, Some(_)) => return Err(bad),
        _ => 0,
    };
    Ok(Choice {
        first: request.first_payment,
        wait,
    })
}

/// What is chosen, and what waits.
pub(crate) struct Chosen {
    pub(crate) now: Choice,
    pub(crate) pending: Option<(Choice, At)>,
    pub(crate) send: (i64, i64),
}

type Found = (
    String,
    i64,
    Option<String>,
    Option<i64>,
    Option<At>,
    i64,
    i64,
);

pub(crate) async fn chosen(tx: &mut Tx<'_>, party: PartyId) -> Result<Chosen, Fault> {
    read_choice(tx.optional::<ChoiceRow>((row(party.to_bytes()),)).await?)
}

fn read_choice(found: Option<Found>) -> Result<Chosen, Fault> {
    let Some((first, wait, next, next_wait, from, latest, taken)) = found else {
        return Ok(Chosen {
            now: Choice::AT_ONCE,
            pending: None,
            send: (0, 0),
        });
    };
    let pending = match (next, next_wait, from) {
        (Some(next), Some(wait), Some(from)) => Some((Choice::read(&next, wait)?, from)),
        _ => None,
    };
    Ok(Chosen {
        now: Choice::read(&first, wait)?,
        pending,
        send: (latest, taken),
    })
}

pub(crate) fn changed(
    party: PartyId,
    kind: &str,
    stricter: bool,
    start: At,
) -> Result<TrustEvent, Fault> {
    let kind = Code::parse(kind).map_err(|_| Fault::Damaged("kind"))?;
    Ok(TrustEvent::ProtectionChanged(TrustProtectionChanged {
        party_id: party,
        kind,
        stricter,
        start: start.0,
    }))
}

/// What a looser choice needs.
struct Loosening {
    given: Given,
    wait: Duration,
}

/// Saves the choice; a stricter one, or the present one, also withdraws what waits.
async fn choose(
    tx: &mut Tx<'_>,
    once: &Once,
    party: PartyId,
    new: Choice,
    loosening: Option<&Loosening>,
) -> Result<SetProtectionResponse, Fault> {
    let id = row(party.to_bytes());
    hold(tx, id).await?;
    tx.run::<EnsureChoice>((id,)).await?;
    let old = chosen(tx, party).await?;
    let looser = new.strictness() < old.now.strictness();
    let answer = if looser {
        let loosening = loosening.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
        // One looser choice waits at a time; the present choice again withdraws it.
        if old.pending.is_some() {
            return Err(TrustError::LooseningWaits.into());
        }
        spend(tx, &loosening.given, "first_payment").await?;
        let proof = keep_proof(tx, id, "first_payment", &loosening.given).await?;
        let wait = i64::try_from(loosening.wait.as_secs()).map_err(|_| Fault::Damaged("wait"))?;
        let (from,) = tx
            .optional::<LoosenChoice>((id, new.first.code(), new.wait, wait, proof))
            .await?
            .ok_or(Fault::Damaged("choice"))?;
        tell(tx, party, changed(party, "first_payment", false, from)?).await?;
        SetProtectionResponse {
            first_payment: old.now.first,
            pending_from: Some(from.0),
        }
    } else {
        tx.run::<SetChoice>((id, new.first.code(), new.wait))
            .await?;
        tx.run::<BumpSend>((&[id],)).await?;
        if new != old.now {
            let now = tx.optional::<crate::queries::Now>(()).await?;
            let (now,) = now.ok_or(Fault::Damaged("now"))?;
            tell(tx, party, changed(party, "first_payment", true, now)?).await?;
        }
        SetProtectionResponse {
            first_payment: new.first,
            pending_from: None,
        }
    };
    once.keep(tx, &answer).await?;
    Ok(answer)
}

impl<P: Ports> TrustModule<P> {
    /// The own party, the company the caller manages, or a ward of the caller; and whether
    /// the caller may choose a looser protection, which a guardian may not (ADR W-0022).
    async fn chooser(
        &self,
        admitted: &Admitted<op::SetProtection>,
        named: Option<PartyId>,
    ) -> Result<(PartyId, bool), Fault> {
        match self.whose(admitted.principal(), named).await? {
            (party, TrustStopBy::Person | TrustStopBy::Company) => Ok((party, true)),
            (party, TrustStopBy::Guardian) => Ok((party, false)),
            _ => Err(Fault::General(GeneralError::NotAllowed)),
        }
    }

    async fn loosening(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetProtection>,
        request: &SetProtectionRequest,
        party: PartyId,
        new: Choice,
    ) -> Result<Loosening, Fault> {
        admitted
            .demand(&[Approval::ApprovePlus])
            .map_err(Fault::General)?;
        let settings = self.ask(self.ports.protective()).await;
        let settings = settings.ok_or_else(Fault::unanswered)?;
        let floor = self.ask(self.ports.first_payment_floor(party)).await;
        let floor = floor.ok_or_else(Fault::unanswered)?.as_secs();
        if new.first != TrustFirstPayment::Off
            && u64::try_from(new.strictness()).is_ok_and(|own| own < floor)
        {
            return Err(Fault::invalid("firstPaymentWait"));
        }
        permits_loosening(self.ask(self.ports.service_level()).await)?;
        self.may_loosen(ctx, admitted, party).await?;
        let given = self.confirmation(admitted, request).await?;
        Ok(Loosening {
            given,
            wait: settings.loosen_wait,
        })
    }

    async fn apply_choice(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetProtection>,
        request: &SetProtectionRequest,
        (party, may_loosen): (PartyId, bool),
        once: &Once,
    ) -> Result<SetProtectionResponse, Fault> {
        let new = wanted(request)?;
        let old = self.chosen_now(ctx, party).await?;
        let looser = new.strictness() < old.now.strictness();
        if looser && !may_loosen {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        let loosening = if looser {
            Some(self.loosening(ctx, admitted, request, party, new).await?)
        } else {
            None
        };
        let loosening = loosening.as_ref();
        self.boundaries.step_boundary(Boundary::new(
            "trust.protect",
            "apply_choice 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(SET), |tx| {
            Box::pin(async move { choose(tx, once, party, new, loosening).await })
        })
        .await
    }

    pub(crate) async fn chosen_now(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<Chosen, Fault> {
        let id = row(party.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<ChoiceRow>((id,)).await;
                    found.map_err(Fault::from)
                })
            })
            .await?;
        read_choice(found)
    }

    /// Answers the change and whether `risk` has yet to learn a stricter one.
    pub(crate) async fn set_choice(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetProtection>,
        request: SetProtectionRequest,
    ) -> Result<(SetProtectionResponse, Option<PartyId>), Fault> {
        let chooser = self.chooser(admitted, request.party_id).await?;
        let party = chooser.0;
        let (once, first) = self.keyed(ctx, admitted, &request, party).await?;
        let answer = if let Some(first) = first {
            first
        } else {
            let done = self
                .apply_choice(ctx, admitted, &request, chooser, &once)
                .await;
            self.free_refused(ctx, &once, SET, done).await?
        };
        let unsent = answer.pending_from.is_none() && !self.push(ctx, party).await?;
        Ok((answer, unsent.then_some(party)))
    }

    pub(crate) async fn get_protections(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetProtection>,
        request: GetProtectionRequest,
    ) -> Result<GetProtectionResponse, Fault> {
        let principal = admitted.principal();
        let (party, _) = self.whose(principal, request.party_id).await?;
        let asking = principal.device().map(|device| device.id);
        let stop = self.present(ctx, party, asking).await?;
        let chosen = self.chosen_now(ctx, party).await?;
        let relations = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let rows = rx.all::<Relations>((row(party.to_bytes()),)).await;
                    rows.map_err(Fault::from)
                })
            })
            .await?;
        // What the institution sets for the customer acts also where the person chose less.
        let floor = self.ask(self.ports.first_payment_floor(party)).await;
        let floor = floor.and_then(|f| i64::try_from(f.as_secs()).ok());
        let mut now = chosen.now;
        if let Some(floor) = floor.filter(|floor| *floor > now.strictness()) {
            now = Choice {
                first: TrustFirstPayment::Wait,
                wait: floor,
            };
        }
        let answers = if principal.caller() == Caller::Staff {
            self.answers_of(ctx, party).await?
        } else {
            Vec::new()
        };
        Ok(GetProtectionResponse {
            stop,
            trusted_persons: relations
                .into_iter()
                .map(relation_view)
                .collect::<Result<_, _>>()?,
            first_payment: now.first,
            first_payment_wait: now.duration()?,
            pending_first_payment: chosen.pending.map(|(choice, _)| choice.first),
            pending_from: chosen.pending.map(|(_, from)| from.0),
            answers,
        })
    }
}

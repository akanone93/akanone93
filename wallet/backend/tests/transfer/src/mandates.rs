// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `Mandates` over `movement`. A run is quoted and submitted as the module `transfers`, with the
//! mandate in place of an approval. Replacing a mandate is not wired and stays refused.

use std::future::{Future, ready};

use kit_contract::{Admitted, Call, Code, Declared, Halted, Module, Principal};
use kit_ids::{MandateId, QuoteId};
use movement::{
    EndMandateRequest, GetStateRequest, MovementAmountMode, MovementApi, MovementLookup,
    MovementMandateState, MovementMandateTerms, MovementMandateUse, MovementProof, MovementRhythm,
    MovementState, PutMandateRequest, QuoteRequest, SubmitRequest,
};
use payment::context;
use transfers::{
    Answered, Down, MandateStanding, MandateTerms, Mandated, Mandates, RunAsk, RunQuote, Standing,
    TransferFrequency, op,
};

use crate::quote::{endpoint, failed, key_text};
use crate::{Host, Real};

fn standing_of(id: String, state: MovementState) -> Standing {
    if state == MovementState::Completed {
        Standing::Completed(id)
    } else {
        Standing::Open(id)
    }
}

impl<H: Host, F: Send + Sync> Real<H, F> {
    fn as_transfers(&self) -> Option<Principal> {
        let purpose = Module::Transfers.purposes().first()?;
        Principal::module(self.parts.cell, Module::Transfers, purpose)
    }

    async fn put(
        &self,
        admitted: &Admitted<op::CreateSchedule>,
        terms: &MandateTerms,
    ) -> Result<Mandated, Halted> {
        let party = admitted.evidence().session().ok_or_else(failed)?.party();
        let approved = admitted.evidence().approval().ok_or_else(failed)?.clone();
        let (mandate_id, confirmation) = (self.parts.mandated)().ok_or_else(failed)?;
        let rhythm = match terms.rhythm {
            TransferFrequency::Daily => MovementRhythm::Daily,
            TransferFrequency::Weekly => MovementRhythm::Weekly,
            TransferFrequency::Monthly => MovementRhythm::Monthly,
            _ => return Err(failed()),
        };
        // A last day is not wired: it is refused, never dropped.
        if terms.last_day.is_some() {
            return Err(failed());
        }
        let request = PutMandateRequest {
            mandate_id,
            party_id: party,
            acting_for: None,
            terms: MovementMandateTerms {
                destination: endpoint(&terms.destination).ok_or_else(failed)?,
                most: terms.most,
                rhythm,
                executions: terms.executions,
                last_day: None,
                program: None,
            },
            confirmation,
            further_evidence: Vec::new(),
            second_person: None,
            replaces: None,
        };
        let principal = self.as_transfers().ok_or_else(failed)?;
        let call = Call::new(
            principal.handing_on(party, approved),
            (self.parts.deadline)(),
        );
        let call = call.with_key(admitted.key().ok_or_else(failed)?.clone());
        let asked = Admitted::<movement::op::PutMandate>::check(&call)?;
        let mut ctx = context(&self.parts.engine, "movement").ok_or_else(failed)?;
        let engine = self.parts.host.engine();
        let answer = MovementApi::put_mandate(engine, &mut ctx, &asked, request).await?;
        let active = answer.mandate.state == MovementMandateState::Active;
        let standing = if active {
            MandateStanding::Active
        } else {
            MandateStanding::Waiting
        };
        let mandate_id = mandate_id.to_string();
        self.mandates.learned(&mandate_id, standing);
        Ok(Mandated {
            mandate_id,
            party_id: party.to_string(),
            owner: Module::Transfers.name().to_owned(),
            active,
            terms: terms.clone(),
        })
    }

    /// A call of `movement` by this module for a run.
    fn keyed<O: Declared>(&self, key: [u8; 16]) -> Result<Admitted<O>, Halted> {
        let principal = self.as_transfers().ok_or_else(failed)?;
        let call = Call::new(principal, (self.parts.deadline)())
            .with_key(key_text(key).ok_or_else(failed)?);
        Ok(Admitted::check(&call)?)
    }

    async fn run_quote(&self, key: [u8; 16], ask: &RunAsk) -> Result<RunQuote, Halted> {
        if let Some(quote_id) = self.mandates.run(key, ask) {
            return Ok(RunQuote {
                quote_id,
                ask: ask.clone(),
            });
        }
        let request = QuoteRequest {
            movement_type: Code::parse(&ask.movement_type).map_err(|_| failed())?,
            source: endpoint(&ask.source).ok_or_else(failed)?,
            destination: endpoint(&ask.destination).ok_or_else(failed)?,
            amount_mode: MovementAmountMode::Send,
            amount: ask.amount,
            parts: Vec::new(),
            structured_reference: None,
            second_person: None,
            counter: None,
            counter_receiver: None,
            service_step: false,
            parent_id: None,
            relation: None,
            mandate: Some(MovementMandateUse {
                mandate_id: MandateId::parse(&ask.mandate_id).map_err(|_| failed())?,
                execution: ask.execution,
                order: None,
            }),
        };
        let asked = self.keyed::<movement::op::Quote>(key)?;
        let mut ctx = context(&self.parts.engine, "movement").ok_or_else(failed)?;
        let engine = self.parts.host.engine();
        let answer = MovementApi::quote(engine, &mut ctx, &asked, request).await?;
        if answer.quote.amount != ask.amount {
            return Err(failed());
        }
        let quote_id = answer.quote.quote_id.to_string();
        self.mandates.keep_run(key, ask.clone(), quote_id.clone());
        Ok(RunQuote {
            quote_id,
            ask: ask.clone(),
        })
    }

    async fn run_submit(
        &self,
        key: [u8; 16],
        ask: &RunAsk,
        quote: &str,
    ) -> Result<Standing, Halted> {
        let request = SubmitRequest {
            quote_id: QuoteId::parse(quote).map_err(|_| failed())?,
            proofs: vec![MovementProof::Mandate(MovementMandateUse {
                mandate_id: MandateId::parse(&ask.mandate_id).map_err(|_| failed())?,
                execution: ask.execution,
                order: None,
            })],
            confirm_duplicate: true,
            note_ref: None,
        };
        let asked = self.keyed::<movement::op::Submit>(key)?;
        let mut ctx = context(&self.parts.engine, "movement").ok_or_else(failed)?;
        let engine = self.parts.host.engine();
        let answer = MovementApi::submit(engine, &mut ctx, &asked, request).await?;
        let moved = answer.movement;
        Ok(standing_of(moved.movement_id.to_string(), moved.state))
    }

    async fn end(&self, mandate: &str) -> Option<()> {
        let request = EndMandateRequest {
            mandate_id: MandateId::parse(mandate).ok()?,
        };
        let principal = self.as_transfers()?;
        let call = Call::new(principal, (self.parts.deadline)());
        let asked = Admitted::<movement::op::EndMandate>::check(&call).ok()?;
        let mut ctx = context(&self.parts.engine, "movement")?;
        let engine = self.parts.host.engine();
        let answer = MovementApi::end_mandate(engine, &mut ctx, &asked, request).await;
        answer.ok()?;
        self.mandates.learned(mandate, MandateStanding::Ended);
        Some(())
    }

    async fn standing_by_quote(&self, quote: &str) -> Option<Option<Standing>> {
        let request = GetStateRequest {
            lookup: MovementLookup::QuoteId(QuoteId::parse(quote).ok()?),
        };
        let principal = self.as_transfers()?;
        let call = Call::new(principal, (self.parts.deadline)());
        let asked = Admitted::<movement::op::GetState>::check(&call).ok()?;
        let mut ctx = context(&self.parts.engine, "movement")?;
        let engine = self.parts.host.engine();
        // Any refusal or missing answer stays unknown: nothing here says "no movement".
        let answer = MovementApi::get_state(engine, &mut ctx, &asked, request).await;
        let moved = answer.ok()?.standing?;
        Some(Some(standing_of(
            moved.movement_id.to_string(),
            moved.state,
        )))
    }
}

impl<H: Host, F: Send + Sync> Mandates for Real<H, F>
where
    Self: Send + Sync,
{
    fn put_mandate(
        &self,
        admitted: &Admitted<op::CreateSchedule>,
        terms: &MandateTerms,
    ) -> impl Future<Output = Result<Mandated, Halted>> + Send {
        self.put(admitted, terms)
    }

    fn replace_mandate(
        &self,
        _: &Admitted<op::ChangeSchedule>,
        _: &MandateTerms,
        _: &str,
    ) -> impl Future<Output = Result<Mandated, Halted>> + Send {
        ready(Err(failed()))
    }

    fn mandate(&self, mandate: &str) -> impl Future<Output = Answered<MandateStanding>> + Send {
        ready(self.mandates.standing(mandate).ok_or(Down))
    }

    async fn end_mandate(&self, mandate: &str) -> Answered<()> {
        self.end(mandate).await.ok_or(Down)
    }

    async fn quote_run(
        &self,
        key: [u8; 16],
        ask: &RunAsk,
    ) -> Result<RunQuote, Result<Standing, Halted>> {
        self.run_quote(key, ask).await.map_err(Err)
    }

    fn submit_run(
        &self,
        key: [u8; 16],
        ask: &RunAsk,
        quote: &str,
    ) -> impl Future<Output = Result<Standing, Halted>> + Send {
        self.run_submit(key, ask, quote)
    }

    async fn run_standing(&self, quote: &str) -> Answered<Option<Standing>> {
        self.standing_by_quote(quote).await.ok_or(Down)
    }
}

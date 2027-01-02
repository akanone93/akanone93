// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `movement` as far as mandates go, and the calendar, as the tests play them.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::unused_async_trait_impl,
    reason = "a test double that counts and awaits nothing"
)]

use std::collections::BTreeMap;

use kit_contract::{Admitted, Halted};
use kit_errors::{UnknownCode, Unresolved};
use kit_ids::MovementId;
use transfers::*;

use crate::world::{Around, ME};

/// What movement does with the next attempts of runs.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Answers {
    #[default]
    Completes,
    Pending,
    Unfunded,
    Refuses,
    /// Movement does the work, but the answer is lost.
    Lost,
    /// The quote is never answered.
    Silent,
    /// A stop order refuses the sending.
    Stopped,
}

#[derive(Default)]
pub(crate) struct Runs {
    pub(crate) answers: Answers,
    /// The answer to `PutMandate`.
    pub(crate) waiting: bool,
    pub(crate) other_party: bool,
    /// A limit that `movement` holds in place of the one that was asked for.
    pub(crate) held_most: Option<kit_money::Money>,
    pub(crate) mandates: BTreeMap<String, (MandateTerms, MandateStanding)>,
    pub(crate) quotes: BTreeMap<[u8; 16], (String, RunAsk)>,
    /// One movement for each quote that was submitted.
    pub(crate) movements: BTreeMap<String, Standing>,
    pub(crate) submits: u32,
}

fn lost() -> Halted {
    let movement = MovementId::parse("mov_01m8qedc00e008000000000001").unwrap();
    Halted::Unknown(Unresolved::new(UnknownCode::DEADLINE_EXCEEDED, movement))
}

impl Around {
    fn new_mandate(&self, terms: &MandateTerms) -> Mandated {
        let mut state = self.state();
        let runs = &mut state.engine_runs;
        let number = runs.mandates.len() + 1;
        let id = format!("mnd_01m8qedc00e00800000000{number:04}");
        let active = !runs.waiting;
        let standing = if active {
            MandateStanding::Active
        } else {
            MandateStanding::Waiting
        };
        runs.mandates.insert(id.clone(), (terms.clone(), standing));
        let party = if runs.other_party {
            crate::world::BOB
        } else {
            ME
        };
        Mandated {
            mandate_id: id,
            party_id: party.to_owned(),
            owner: "transfers".to_owned(),
            active,
            terms: MandateTerms {
                most: runs.held_most.unwrap_or(terms.most),
                ..terms.clone()
            },
        }
    }
}

impl Mandates for Around {
    async fn put_mandate(
        &self,
        _: &Admitted<op::CreateSchedule>,
        terms: &MandateTerms,
    ) -> Result<Mandated, Halted> {
        Ok(self.new_mandate(terms))
    }

    async fn replace_mandate(
        &self,
        _: &Admitted<op::ChangeSchedule>,
        terms: &MandateTerms,
        former: &str,
    ) -> Result<Mandated, Halted> {
        let answer = self.new_mandate(terms);
        let mut state = self.state();
        if let Some(old) = state.engine_runs.mandates.get_mut(former) {
            old.1 = MandateStanding::Ended;
        }
        Ok(answer)
    }

    async fn mandate(&self, mandate: &str) -> Answered<MandateStanding> {
        let state = self.state();
        state
            .engine_runs
            .mandates
            .get(mandate)
            .map(|m| m.1)
            .ok_or(Down)
    }

    async fn end_mandate(&self, mandate: &str) -> Answered<()> {
        let mut state = self.state();
        let found = state.engine_runs.mandates.get_mut(mandate).ok_or(Down)?;
        found.1 = MandateStanding::Ended;
        Ok(())
    }

    async fn quote_run(
        &self,
        key: [u8; 16],
        ask: &RunAsk,
    ) -> Result<RunQuote, Result<Standing, Halted>> {
        let mut state = self.state();
        let runs = &mut state.engine_runs;
        if runs.answers == Answers::Silent {
            return Err(Err(lost()));
        }
        let active = runs.mandates.get(&ask.mandate_id);
        if active.is_none_or(|m| {
            m.1 != MandateStanding::Active || ask.amount.minor_units() > m.0.most.minor_units()
        }) {
            return Err(Ok(Standing::Refused));
        }
        let number = runs.quotes.len() + 1;
        let (quote, stored) = runs.quotes.entry(key).or_insert_with(|| {
            (
                format!("qte_01m8qedc00e00800000001{number:04}"),
                ask.clone(),
            )
        });
        Ok(RunQuote {
            quote_id: quote.clone(),
            ask: stored.clone(),
        })
    }

    async fn submit_run(&self, _: [u8; 16], ask: &RunAsk, quote: &str) -> Result<Standing, Halted> {
        let mut state = self.state();
        let runs = &mut state.engine_runs;
        runs.submits += 1;
        if let Some(first) = runs.movements.get(quote) {
            return Ok(first.clone());
        }
        let ended = runs
            .mandates
            .get(&ask.mandate_id)
            .is_none_or(|m| m.1 != MandateStanding::Active);
        if runs.answers == Answers::Stopped {
            return Err(Halted::from(kit_errors::GeneralError::StoppedForSafety));
        }
        if ended || runs.answers == Answers::Refuses {
            return Ok(Standing::Refused);
        }
        let id = format!("mov_01m8qedc00e00800000002{:04}", runs.movements.len() + 1);
        let standing = match runs.answers {
            Answers::Unfunded => return Ok(Standing::Unfunded),
            Answers::Pending => Standing::Open(id),
            _ => Standing::Completed(id),
        };
        runs.movements.insert(quote.to_owned(), standing.clone());
        if runs.answers == Answers::Lost {
            return Err(lost());
        }
        Ok(standing)
    }

    async fn run_standing(&self, quote: &str) -> Answered<Option<Standing>> {
        let state = self.state();
        Ok(state.engine_runs.movements.get(quote).cloned())
    }
}

impl Calendar for Around {
    fn local_now(&self) -> LocalNow {
        let state = self.state();
        LocalNow {
            date: state.today.clone(),
            minute: state.minute,
        }
    }

    fn closed_days(&self, _: &[&str]) -> Vec<String> {
        self.state().closed.clone()
    }
}

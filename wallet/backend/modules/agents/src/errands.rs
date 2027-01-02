// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a later run does outside. An errand is marked only after it was done, and what is
//! asked again changes nothing there.

use kit_db::{At, Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::core::{agent_of, read_id, tell};
use crate::fault::{DAMAGED, Fault};
use crate::queries::{
    CardFacts, CloseOverdue, CounterFacts, CustomerOf, DueErrands, ErrandDone, Overdue,
    RebalanceEnd, RebalanceLate, RebalanceOutlet, ServiceFacts, Unanswered,
};
use crate::{AgentCashHandoverQuestioned, AgentEvent, AgentModule, Look, Notice, Outside, Values};

impl<O: Outside> AgentModule<O> {
    /// Ends overdue shifts and runs the errands that are due.
    pub(crate) async fn errands(
        &self,
        ctx: &mut Context,
        values: &Values,
        page: i64,
    ) -> Result<(), Fault> {
        let now = self.clock.now();
        let before = now
            .unix_millis()
            .saturating_sub(values.shift_max_seconds.saturating_mul(1000));
        let before =
            kit_ids::Instant::from_unix_millis(before).map_err(|_| crate::fault::DAMAGED)?;
        self.boundaries
            .step_boundary(Boundary::new("agent.Tend", "shifts", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("agent.Tend"), |tx| {
            Box::pin(async move {
                tx.optional::<CloseOverdue>((At(before), At(now), page))
                    .await?;
                tx.optional::<RebalanceEnd>((At(now), page)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        self.payouts(ctx, values, page).await?;
        let due = ctx
            .read_boxed(|tx| {
                Box::pin(
                    async move { Ok::<_, Fault>(tx.all::<DueErrands>((At(now), page)).await?) },
                )
            })
            .await?;
        let mut failed = None;
        for (id, kind, subject, party) in due {
            // One errand without an answer does not hold back the others.
            if let Err(fault) = self.errand(ctx, &kind, &subject, &party).await {
                failed = Some(fault);
                continue;
            }
            self.boundaries.step_boundary(Boundary::new(
                "agent.Tend",
                "errand_done",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("agent.Tend"), |tx| {
                Box::pin(async move {
                    tx.run::<ErrandDone>((id, At(now))).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        failed.map_or(Ok(()), Err)
    }

    async fn errand(
        &self,
        ctx: &mut Context,
        kind: &str,
        subject: &str,
        party: &str,
    ) -> Result<(), Fault> {
        let notice = match kind {
            "difference" => Notice::CashDifference {
                shift: subject.to_owned(),
            },
            "not_counted" => Notice::ShiftNotCounted {
                shift: subject.to_owned(),
            },
            "cash_in" => self.deposited(ctx, subject).await?,
            "counter" => self.paid_at_outlet(ctx, subject).await?,
            "receipt" | "failed" | "served" => self.receipt(ctx, kind, subject).await?,
            "paid" | "ask" | "disputed" | "resolved" => {
                let (amount_minor, _, _, _, _, reference) = self.facts(ctx, subject).await?;
                match kind {
                    "paid" => Notice::CashOutPaid {
                        amount_minor,
                        reference,
                    },
                    "ask" => Notice::HandoverAsked { reference },
                    "disputed" => Notice::HandoverDisputed { reference },
                    _ => Notice::HandoverDecided { reference },
                }
            }
            "rb_trace" | "closed_report" | "visit_due" => {
                self.boundaries.step_boundary(Boundary::new(
                    "agent.Tend",
                    "review",
                    Moment::BeforeSending,
                ));
                let look = Look {
                    about: named(subject).ok_or(DAMAGED)?,
                    reason: match kind {
                        "rb_trace" => "rebalance_ended",
                        "visit_due" => "visit_due",
                        _ if subject.starts_with("commission") => "commission_owed",
                        _ => "reported_closed",
                    },
                    finding: subject.to_owned(),
                };
                return Ok(self.outside.review(&look).await?);
            }
            "case" => {
                self.boundaries.step_boundary(Boundary::new(
                    "agent.Tend",
                    "case",
                    Moment::BeforeSending,
                ));
                let agent = read_id(party)?;
                return Ok(self.outside.open_case(subject, agent).await?);
            }
            "review" => {
                let (.., reference) = self.facts(ctx, subject).await?;
                self.boundaries.step_boundary(Boundary::new(
                    "agent.Tend",
                    "review",
                    Moment::BeforeSending,
                ));
                let look = Look {
                    about: subject.to_owned(),
                    reason: "handover",
                    finding: reference,
                };
                return Ok(self.outside.review(&look).await?);
            }
            "handover_due" | "handover_unanswered" => {
                return self.handover_late(ctx, kind, subject).await;
            }
            "card" => Notice::CardHandedOut {
                outlet_number: self.card_outlet(ctx, subject).await?,
                reference: subject.to_owned(),
            },
            "rb_ended" => Notice::RebalanceEnded {
                request: subject.to_owned(),
            },
            "rb_ask" => Notice::RebalanceAsked {
                request: subject.to_owned(),
            },
            "rb_late" | "rb_review" => return self.rebalance_late(ctx, kind, subject).await,
            _ => return Err(crate::fault::DAMAGED),
        };
        self.tell_party(read_id(party)?, notice).await
    }

    /// The receipt of a cash-out, or that a service did not go through (AGT-105).
    async fn receipt(&self, ctx: &mut Context, kind: &str, quote: &str) -> Result<Notice, Fault> {
        let (amount_minor, _, currency, outlet_number, outlet_name, reference) =
            self.facts(ctx, quote).await?;
        Ok(if kind == "served" {
            Notice::ServiceDone {
                outlet_number,
                reference,
            }
        } else if kind == "failed" {
            Notice::ServiceFailed {
                outlet_number,
                reference,
            }
        } else {
            Notice::CashWithdrawn {
                amount_minor,
                currency,
                outlet_number,
                outlet_name,
                reference,
            }
        })
    }

    async fn card_outlet(&self, ctx: &mut Context, handout: &str) -> Result<String, Fault> {
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<CardFacts>((handout,)).await?) })
            })
            .await?;
        Ok(found.ok_or(crate::fault::DAMAGED)?.0)
    }

    async fn rebalance_late(
        &self,
        ctx: &mut Context,
        kind: &str,
        request: &str,
    ) -> Result<(), Fault> {
        let answer = self.values().await?.handover_answer_seconds;
        let now = At(self.clock.now());
        self.boundaries.step_boundary(Boundary::new(
            "agent.Tend",
            "rebalance",
            Moment::BeforeChange,
        ));
        let open = ctx
            .transaction_boxed(Cause::operation("agent.Tend"), |tx| {
                Box::pin(async move {
                    let params = (request, kind, now, answer);
                    Ok::<_, Fault>(tx.optional::<RebalanceLate>(params).await?)
                })
            })
            .await?;
        if kind == "rb_review" && open == Some((true,)) {
            self.boundaries.step_boundary(Boundary::new(
                "agent.Tend",
                "review",
                Moment::BeforeSending,
            ));
            let look = Look {
                about: self.asking_outlet(ctx, request).await?,
                reason: "rebalance_unanswered",
                finding: request.to_owned(),
            };
            self.outside.review(&look).await?;
        }
        Ok(())
    }

    /// The outlet that asked for the money.
    async fn asking_outlet(&self, ctx: &mut Context, request: &str) -> Result<String, Fault> {
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move {
                    Ok::<_, Fault>(tx.optional::<RebalanceOutlet>((request,)).await?)
                })
            })
            .await?;
        found.map(|(outlet,)| outlet).ok_or(DAMAGED)
    }

    /// No confirmation in time: both are asked, later staff are (AGT-066).
    async fn handover_late(&self, ctx: &mut Context, kind: &str, quote: &str) -> Result<(), Fault> {
        let answer = self.values().await?.handover_answer_seconds;
        let now = At(self.clock.now());
        let first = kind == "handover_due";
        self.boundaries.step_boundary(Boundary::new(
            "agent.Tend",
            "handover",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("agent.Tend"), |tx| {
            Box::pin(async move {
                if first {
                    tx.optional::<Overdue>((quote, now, answer)).await?;
                } else if let Some((Some(movement), Some(outlet))) =
                    tx.optional::<Unanswered>((quote, now)).await?
                {
                    let asked = tx.optional::<CustomerOf>((&*movement,)).await?;
                    let (customer,) = asked.ok_or(DAMAGED)?;
                    let event = AgentCashHandoverQuestioned {
                        party_id: read_id(&customer)?,
                        agent_id: agent_of(tx, &outlet).await?.0,
                        movement_id: read_id(&movement)?,
                        outlet_id: read_id(&outlet)?,
                    };
                    tell(tx, &outlet, AgentEvent::CashHandoverQuestioned(event)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn facts(
        &self,
        ctx: &mut Context,
        quote: &str,
    ) -> Result<(i64, i64, String, String, String, String), Fault> {
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(
                    async move { Ok::<_, Fault>(tx.optional::<ServiceFacts>((quote,)).await?) },
                )
            })
            .await?;
        found.ok_or(crate::fault::DAMAGED)
    }

    async fn paid_at_outlet(&self, ctx: &mut Context, quote: &str) -> Result<Notice, Fault> {
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(
                    async move { Ok::<_, Fault>(tx.optional::<CounterFacts>((quote,)).await?) },
                )
            })
            .await?;
        let (amount_minor, currency, outlet_number, outlet_name, reference) =
            found.ok_or(DAMAGED)?;
        Ok(Notice::PaidAtOutlet {
            amount_minor,
            currency,
            outlet_number,
            outlet_name,
            reference,
        })
    }

    async fn deposited(&self, ctx: &mut Context, quote: &str) -> Result<Notice, Fault> {
        let (amount_minor, fee_minor, currency, outlet_number, outlet_name, reference) =
            self.facts(ctx, quote).await?;
        Ok(Notice::CashDeposited {
            amount_minor,
            fee_minor,
            currency,
            outlet_number,
            outlet_name,
            reference,
        })
    }

    pub(crate) async fn tell_party(&self, party: PartyId, notice: Notice) -> Result<(), Fault> {
        self.boundaries
            .step_boundary(Boundary::new("agent.Tend", "notify", Moment::BeforeSending));
        Ok(self.outside.notify(party, notice).await?)
    }
}

/// The first ID of an entity in a finding.
fn named(finding: &str) -> Option<String> {
    let mut words = finding.split([' ', ':', ',', '=']);
    let found = words.find(|word| kit_contract::EntityRef::parse(word).is_ok());
    found.map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::named;

    #[test]
    fn a_finding_names_what_it_is_about() {
        let outlet = "agt_01m8qedc00e008000000000001";
        for finding in [
            format!("outlet {outlet} visit due, last never"),
            format!(
                "rebalance 01923f8e-7c1a-7000-8000-000000000000 ended: requester {outlet} confirmed=t, helper none"
            ),
        ] {
            assert_eq!(named(&finding).as_deref(), Some(outlet));
        }
        assert_eq!(named("nothing is named"), None);
    }
}

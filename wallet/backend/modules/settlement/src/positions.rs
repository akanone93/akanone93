// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the counterparties owe and are owed, the caps over it, and what the module proposes
//! (settlement.md 4.5 and 5.5).

use kit_db::Context;
use serde_json::json;

use crate::SettlementError;
use crate::calc::{add, sub};
use crate::fault::{Fault, down};
use crate::module::SettlementModule;
use crate::ports::Outside;
use crate::sides::{Facts, Need};
use crate::work::DAMAGED;

/// Daily amount × (refill days + 1).
pub(crate) fn cap(facts: &Facts) -> Result<i64, Fault> {
    let days = add(i64::from(facts.refill_days), 1)?;
    facts.daily.checked_mul(days).ok_or(DAMAGED)
}

/// What to propose for a need, with its purpose; nothing where nothing is to be done.
pub(crate) fn proposal(need: Need) -> Result<Option<(&'static str, i64)>, Fault> {
    let (purpose, amount) = match need {
        Need::Advance { rest, expected_use } => ("in_advance", sub(expected_use, rest)?),
        Need::Supply {
            held,
            need,
            reserve,
        } => ("supply", sub(held, add(need, reserve)?)?),
        // Only the amount on which both agree (STL-045).
        Need::Net { ledger, reported } => ("net_payment", ledger.min(reported)),
    };
    Ok((amount > 0).then_some((purpose, amount)))
}

impl<O: Outside> SettlementModule<O> {
    /// A movement with this counterparty was booked or is under way: the exposure is computed
    /// again, at once (`STL-040` to `STL-042`).
    ///
    /// # Errors
    /// `BatchState` if a part did not answer: nothing changes, and the news comes again.
    pub async fn moved(
        &self,
        ctx: &mut Context,
        counterparty: &str,
        currency: &str,
    ) -> Result<(), SettlementError> {
        let done = self.look(ctx, counterparty, currency).await;
        done.map_err(|_| SettlementError::BatchState)
    }

    async fn look(&self, ctx: &mut Context, who: &str, currency: &str) -> Result<(), Fault> {
        let facts = self
            .outside
            .position(who, currency)
            .await
            .map_err(|_| down())?;
        let shares = self.outside.shares().await.ok_or_else(down)?;
        let terms = self.outside.terms(currency).await.ok_or_else(down)?;
        let request = json!({"counterparty": who, "currency": currency,
            "owedToUs": facts.owed_to_us, "owedByUs": facts.owed_by_us,
            "inFlight": facts.in_flight, "cap": cap(&facts)?, "seen": facts.seen});
        let given = json!({"at": self.clock.now().to_string(), "first": shares.first,
            "second": shares.second, "day": terms.business_date});
        let work = ("note_position", &request, &given);
        self.note(ctx, "settlement.NotePosition", work).await?;
        // Staff are told now, not with the next run of the worker (STL-041).
        self.run_errands(ctx).await
    }

    /// What the day proposes. An account outside the register gets no proposal.
    pub(crate) async fn propose(&self, ctx: &mut Context, day: &str) -> Result<(), Fault> {
        let given = json!({"at": self.clock.now().to_string(), "day": day});
        for needed in self.outside.needs().await.map_err(|_| down())? {
            let Some((purpose, amount)) = proposal(needed.need)? else {
                continue;
            };
            let entry = self.outside.destination(&needed.destination_id).await;
            let entry = entry.map_err(|_| down())?;
            if !entry.is_some_and(|e| e.active && !e.ended && e.counterparty == needed.counterparty)
            {
                continue;
            }
            let request = json!({"purpose": purpose, "counterparty": needed.counterparty,
                "currency": needed.currency, "amount": amount, "accountId": needed.account_id,
                "destinationId": needed.destination_id});
            let work = ("propose", &request, &given);
            self.note(ctx, "settlement.Propose", work).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{cap, proposal};
    use crate::sides::{Facts, Need};

    // Verifies: STL-043 (U), STL-045 (I). Example: STL-044/a (I).
    #[test]
    fn a_proposal_is_what_is_missing_and_what_both_agree_on() {
        let of = |need| proposal(need).ok().flatten();
        let supply = Need::Supply {
            held: 900_000_000,
            need: 300_000_000,
            reserve: 50_000_000,
        };
        assert_eq!(of(supply), Some(("supply", 550_000_000)));
        let advance = |rest| Need::Advance {
            rest,
            expected_use: 500,
        };
        assert_eq!(of(advance(200)), Some(("in_advance", 300)));
        assert_eq!(of(advance(500)), None);
        let net = |ledger, reported| Need::Net { ledger, reported };
        assert_eq!(of(net(1000, 900)), Some(("net_payment", 900)));
        assert_eq!(of(net(900, 1000)), Some(("net_payment", 900)));
        assert_eq!(of(net(900, 0)), None);
        assert!(
            proposal(Need::Supply {
                held: i64::MIN,
                need: 1,
                reserve: 1
            })
            .is_err()
        );
    }

    // Verifies: STL-041 (L).
    #[test]
    fn a_cap_is_the_daily_amount_for_the_refill_days_and_one_more() {
        let mut facts = Facts {
            owed_to_us: 0,
            owed_by_us: 0,
            in_flight: 0,
            daily: 200_000_000,
            refill_days: 2,
            seen: 1,
        };
        assert_eq!(cap(&facts).ok(), Some(600_000_000));
        facts.daily = i64::MAX;
        assert!(cap(&facts).is_err());
    }
}

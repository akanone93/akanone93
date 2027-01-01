// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the processor of the machines asks and reports about cash with a code (`CRD-082` to
//! `CRD-084`). An answer is stored before it leaves, a yes is given once, and every no is the
//! same.

use aws_lc_rs::constant_time::verify_slices_are_equal;
use kit_contract::{Admitted, Wire};
use kit_db::Tx;
use kit_errors::GeneralError;
use kit_money::Money;
use serde_json::{Value, json};

use crate::cash::{CashRow, CodeTyped, hex, lock_order, save_order, tell_ended};
use crate::module::{CardModule, connector};
use crate::ports::CashSettings;
use crate::queries::{CashByNumber, CashTries, CashWrong, FindCashQuestion, InsertCashQuestion};
use crate::store::{Fault, Once, message, not_found};
use crate::{
    CardEvent, HandleCashReportRequest, HandleCashReportResponse, HandleCashRequestRequest,
    HandleCashRequestResponse, op,
};

fn millis(time: core::time::Duration) -> i64 {
    i64::try_from(time.as_millis()).unwrap_or(i64::MAX)
}

/// How often this machine or person was wrong within the window, with the row locked.
async fn tries(
    tx: &mut Tx<'_>,
    (kind, who): (&str, &str),
    now: i64,
    cash: &CashSettings,
) -> Result<u32, Fault> {
    let asked = (kind, who, now, millis(cash.attempt_window));
    let (wrong,) = (tx.optional::<CashTries>(asked).await?).ok_or(Fault::Damaged("tries"))?;
    u32::try_from(wrong).map_err(|_| Fault::Damaged("tries"))
}

fn answer(row: Option<&CashRow>) -> Result<HandleCashRequestResponse, Fault> {
    message(match row {
        Some(row) => json!({"decision": "CARD_DECISION_APPROVE",
            "approvedAmount": row.amount()?.write()}),
        None => json!({"decision": "CARD_DECISION_DECLINE"}),
    })
}

impl CardModule {
    /// Whether a machine may give cash. The transaction commits before the answer leaves.
    pub(crate) async fn cash_question(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::HandleCashRequest>,
        request: HandleCashRequestRequest,
    ) -> Result<HandleCashRequestResponse, Fault> {
        let processor = connector(admitted);
        let (reference, machine) = (request.request_ref.as_str(), request.machine_ref.as_str());
        let number = request.number.as_str();
        let code = request.code.reveal_for(&CodeTyped).as_str();
        // The question holds the code, so that only a keyed hash of it is kept.
        let amount = request.amount.write().to_string();
        let parts = [reference, machine, number, code, &amount];
        let content = hex(&self.keyed("cash question v1", &parts));
        let now = self.now_ms();
        let once = Once::of(admitted, &json!({ "question": content }))?;
        if let Some(first) = once.answered(tx).await? {
            return Ok(first);
        }
        // The questions of one machine stand in a row here, and so do the repeats of one.
        let at = format!("{processor}:{machine}");
        let machine = ("machine", at.as_str());
        let cash = self.settings().cash;
        let wrong = match &cash {
            Some(cash) => tries(tx, machine, now, cash).await?,
            None => 0,
        };
        let asked = (&*processor, reference, &*content);
        if let Some((same, order)) = tx.optional::<FindCashQuestion>(asked).await? {
            if !same {
                return Err(GeneralError::KeyReused.into());
            }
            let first = match order {
                Some(order) => answer(Some(&lock_order(tx, &order).await?))?,
                None => answer(None)?,
            };
            return once.answer(tx, first).await;
        }
        let given = match &cash {
            Some(cash) if wrong < cash.machine_attempts => {
                let typed = (number, code, request.amount);
                self.cash_for(tx, typed, now, cash).await?
            }
            _ => None,
        };
        if given.is_none() {
            tx.run::<CashWrong>(machine).await?;
        }
        let order = given.as_ref().map(|row| row.id.as_str());
        tx.run::<InsertCashQuestion>((&processor, reference, &content, order, now))
            .await?;
        once.answer(tx, answer(given.as_ref())?).await
    }

    /// The order of this number and code, moved to `asked`; a wrong code counts for its person.
    async fn cash_for(
        &self,
        tx: &mut Tx<'_>,
        (number, code, amount): (&str, &str, Money),
        now: i64,
        cash: &CashSettings,
    ) -> Result<Option<CashRow>, Fault> {
        let found = tx.optional::<CashByNumber>((number,)).await?;
        let Some((id,)) = found else {
            // As much work as for an order, so that the time tells nothing.
            let _ = self.code_mark(number, code);
            return Ok(None);
        };
        let mark = self.code_mark(&id, code);
        let mut row = lock_order(tx, &id).await?;
        let kept = row.code_hash.as_deref().unwrap_or_default();
        let right = verify_slices_are_equal(kept.as_bytes(), mark.as_bytes()).is_ok();
        if row.state != "ready" || row.ends_ms <= now {
            return Ok(None);
        }
        if !right {
            let party = row.party_id.clone();
            let person = ("person", party.as_str());
            let before = tries(tx, person, now, cash).await?;
            tx.run::<CashWrong>(person).await?;
            if before.saturating_add(1) >= cash.attempts {
                row.end("locked", now);
                save_order(tx, &row).await?;
                tell_ended(tx, &row, "wrong_codes").await?;
            }
            return Ok(None);
        }
        if amount != row.amount()? {
            return Ok(None);
        }
        "asked".clone_into(&mut row.state);
        row.asked_ms = Some(now);
        row.next_ms = now.saturating_add(millis(cash.report_time));
        save_order(tx, &row).await?;
        Ok(Some(row))
    }

    pub(crate) async fn cash_report(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::HandleCashReport>,
        request: HandleCashReportRequest,
    ) -> Result<HandleCashReportResponse, Fault> {
        let processor = connector(admitted);
        let mut written = request.write();
        if let Value::Object(fields) = &mut written {
            // A processor signs a repeat anew.
            fields.remove("statement");
        }
        let once = Once::of(admitted, &written)?;
        if let Some(first) = once.answered(tx).await? {
            return Ok(first);
        }
        let reference = request.request_ref.as_str();
        let asked = (&*processor, reference, "");
        let found = tx.optional::<FindCashQuestion>(asked).await?;
        let Some((_, order)) = found else {
            if request.given.is_some() {
                self.parts.alerts.raise("card.cashUnordered", "");
            }
            return Err(not_found());
        };
        match order {
            Some(order) => self.cash_told(tx, &order, request.given).await?,
            // Cash without a yes: nobody's money is taken for it, and staff must ask.
            None if request.given.is_some() => self.parts.alerts.raise("card.cashUnordered", ""),
            None => {}
        }
        once.answer(tx, HandleCashReportResponse { accepted: true })
            .await
    }

    /// Takes what a machine has done, from its report or from an enquiry. The first word
    /// stands; another one is for the staff.
    pub(crate) async fn cash_told(
        &self,
        tx: &mut Tx<'_>,
        order: &str,
        given: Option<Money>,
    ) -> Result<(), Fault> {
        let mut row = lock_order(tx, order).await?;
        let whole = row.amount()?;
        let minor = given.map(Money::minor_units);
        let known = match (row.state.as_str(), minor) {
            ("asked", _) => false,
            ("given", Some(minor)) => row.given_minor == Some(minor),
            ("not_given", None) => true,
            _ => {
                self.parts.alerts.raise("card.cashContradiction", "");
                return Ok(());
            }
        };
        let possible = given.is_none_or(|given| {
            given.currency() == whole.currency()
                && (1..=row.amount_minor).contains(&given.minor_units())
        });
        if known {
            return Ok(());
        }
        if !possible || row.state != "asked" {
            // The reservation stays until somebody knows.
            self.parts.alerts.raise("card.cashContradiction", "");
            return Ok(());
        }
        row.given_minor = minor;
        let ended = if minor.is_some() {
            "given"
        } else {
            "not_given"
        };
        row.end(ended, self.now_ms());
        save_order(tx, &row).await?;
        let Some(given) = given else {
            return tell_ended(tx, &row, "not_given").await;
        };
        let data = json!({"orderId": row.id, "amount": given.write(), "partyId": row.party_id});
        let event = CardEvent::CashGiven(message(data)?);
        kit_events::write(tx, &row.id, &event).await?;
        Ok(())
    }
}

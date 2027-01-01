// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Cash from a machine with a code, as the person orders it (`CRD-080`, `CRD-081`, `CRD-085`).
//! The offer and the reservation are those of `movement`; the code exists only once the money is
//! reserved, and only its keyed hash is kept.

use aws_lc_rs::hmac;
use kit_class::Purpose;
use kit_contract::{Admitted, PersonalText, Wire as _};
use kit_db::{Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::HoldId;
use kit_money::{Currency, Money};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::module::{CardModule, clean, person, transaction};
use crate::ports::{CashAsk, CashHold, CashSettings, Said};
use crate::queries::{CashOrders, InsertCash, LockCash, LockHolder, OpenCash, SaveCash};
use crate::reversal::{amount_of, uuid};
use crate::store::{Fault, Once, message, moment, not_found, refused};
use crate::{
    CancelCashRequest, CancelCashResponse, CardCashOrder, CardError, CardEvent,
    ListCashOrdersRequest, ListCashOrdersResponse, PrepareCashRequest, PrepareCashResponse,
    ShowCashCodeRequest, ShowCashCodeResponse, op,
};

/// A minute, by which the clocks of two programs may differ.
const MINUTE: i64 = 60_000;

/// The one purpose for which a typed code leaves its wrapper: the comparison with the order.
pub(crate) struct CodeTyped;

impl Purpose for CodeTyped {
    fn name(&self) -> &'static str {
        "card.cash_code_typed"
    }
}

/// The row of an order.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CashRow {
    pub(crate) id: String,
    pub(crate) party_id: String,
    wallet: String,
    currency: String,
    pub(crate) amount_minor: i64,
    total_minor: i64,
    pub(crate) quote_id: String,
    pub(crate) movement_id: Option<String>,
    number: Option<String>,
    pub(crate) code_hash: Option<String>,
    pub(crate) ends_ms: i64,
    created_ms: i64,
    pub(crate) asked_ms: Option<i64>,
    pub(crate) state: String,
    pub(crate) given_minor: Option<i64>,
    /// `open`, then `due` until `movement` has heard the end, then `done`.
    pub(crate) money: String,
    pub(crate) next_ms: i64,
}

impl CashRow {
    pub(crate) fn amount(&self) -> Result<Money, Fault> {
        amount_of(&self.currency, self.amount_minor)
    }

    /// Ends the order; the job tells `movement` at once.
    pub(crate) fn end(&mut self, state: &str, now: i64) {
        state.clone_into(&mut self.state);
        "due".clone_into(&mut self.money);
        self.next_ms = now;
    }

    pub(crate) fn view(&self) -> Result<CardCashOrder, Fault> {
        let counts = self.state == "ready";
        let money =
            |minor: i64| json!({"currencyCode": self.currency, "minorUnits": minor.to_string()});
        message(json!({
            "orderId": self.id, "amount": money(self.amount_minor),
            "total": money(self.total_minor),
            "state": format!("CARD_CASH_STATE_{}", self.state.to_ascii_uppercase()),
            "number": self.number.as_ref().filter(|_| counts),
            "given": self.given_minor.map(money),
            "endsAt": moment(self.ends_ms)?, "createdAt": moment(self.created_ms)?,
        }))
    }
}

/// The ID of an order as the key of its row.
fn key_of(id: &str) -> Result<RowId, Fault> {
    let plain: String = id.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&plain, 16).map_err(|_| not_found())?;
    Ok(RowId::new(number.to_be_bytes()))
}

/// The order with its row locked until the transaction ends.
pub(crate) async fn lock_order(tx: &mut Tx<'_>, id: &str) -> Result<CashRow, Fault> {
    let found = tx.lock::<LockCash>(&[key_of(id)?]).await?;
    let (text,) = found.into_iter().next().ok_or_else(not_found)?;
    serde_json::from_str(&text).map_err(|_| Fault::Damaged("order"))
}

pub(crate) async fn save_order(tx: &mut Tx<'_>, row: &CashRow) -> Result<(), Fault> {
    let text = serde_json::to_string(row).map_err(|_| Fault::Damaged("order"))?;
    tx.run::<SaveCash>((&row.id, &text)).await?;
    Ok(())
}

/// Says that an order with reserved money has ended without cash.
pub(crate) async fn tell_ended(tx: &mut Tx<'_>, row: &CashRow, reason: &str) -> Result<(), Fault> {
    if row.movement_id.is_none() {
        // Nobody has seen a code, and nothing is promised.
        return Ok(());
    }
    let data = json!({"orderId": row.id, "amount": {"currencyCode": row.currency,
        "minorUnits": row.amount_minor.to_string()}, "reason": reason, "partyId": row.party_id});
    let event = CardEvent::CashEnded(message(data)?);
    kit_events::write(tx, &row.id, &event).await?;
    Ok(())
}

/// Refuses an amount that no machine can give.
fn payable(amount: Money, currency: Currency, step: i64) -> Result<(), Fault> {
    if amount.currency() != currency || amount.minor_units() <= 0 {
        return Err(GeneralError::InvalidRequest { field: "amount" }.into());
    }
    if step > 0 && amount.minor_units().checked_rem(step) != Some(0) {
        let step = Money::new(currency, step);
        return Err(refused(CardError::CashAmount { step }));
    }
    Ok(())
}

impl CardModule {
    pub(crate) fn cash_settings(&self) -> Result<CashSettings, Fault> {
        let cash = self.settings().cash;
        cash.ok_or_else(|| refused(CardError::CashNotOffered))
    }

    /// A keyed hash of these parts, each with its length, for this use only.
    pub(crate) fn keyed(&self, of: &str, parts: &[&str]) -> [u8; 32] {
        let key = hmac::Key::new(hmac::HMAC_SHA256, &self.parts.code_key);
        let mut with = hmac::Context::with_key(&key);
        for part in core::iter::once(&of).chain(parts) {
            let length = u64::try_from(part.len()).unwrap_or(u64::MAX);
            with.update(&length.to_be_bytes());
            with.update(part.as_bytes());
        }
        let mut out = [0; 32];
        for (to, from) in out.iter_mut().zip(with.sign().as_ref()) {
            *to = *from;
        }
        out
    }

    /// What is kept of a code.
    pub(crate) fn code_mark(&self, order: &str, code: &str) -> String {
        hex(&self.keyed("cash code hash v1", &[order, code]))
    }

    /// The code that this request shows. The same request shows the same one again, because its
    /// answer may have been lost; no other request shows a code (`CRD-081`).
    fn code_of(&self, order: &str, once: &Once) -> String {
        let mark = self.keyed("cash code v1", &[order, &once.scoped_key()]);
        digits(&mark, 6)
    }

    pub(crate) async fn order_cash(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareCash>,
        request: PrepareCashRequest,
    ) -> Result<PrepareCashResponse, Fault> {
        let cash = self.cash_settings()?;
        let once = Once::of(admitted, &clean(&request)?)?;
        let party = person(admitted)?.to_string();
        let (first, holder) = (once.clone(), party.clone());
        let stored = transaction(&self.boundaries, ctx, "card.PrepareCash", move |tx| {
            let (once, holder) = (first.clone(), holder.clone());
            Box::pin(async move {
                let stored = once.answered::<PrepareCashResponse>(tx).await?;
                if stored.is_none() {
                    may_order(tx, &holder).await?;
                }
                Ok(stored)
            })
        })
        .await?;
        if let Some(first) = stored {
            return Ok(first);
        }
        let wallet = request.wallet_id.to_string();
        let funding = self.parts.products.funding(&wallet).await;
        let funding = funding.filter(|f| f.owner.to_string() == party);
        let funding = funding.ok_or_else(not_found)?;
        payable(request.amount, funding.currency, cash.step)?;
        let ask = CashAsk {
            key: once.scoped_key(),
            wallet: wallet.clone(),
            partner: cash.partner.clone(),
            amount: request.amount,
        };
        let now = self.now_ms();
        let offer = match self.parts.cash.quote_cash(&ask).await {
            Said::Done(offer) => offer,
            Said::Refused => return Err(GeneralError::NotAllowed.into()),
            Said::Unconfirmed => return Err(down()),
        };
        let quote = &offer.quote;
        let lifetime = i64::try_from(cash.lifetime.as_millis()).unwrap_or(i64::MAX);
        let latest = now.saturating_add(lifetime).saturating_add(MINUTE);
        let sound = quote.amount == request.amount
            && quote.total.currency() == request.amount.currency()
            && quote.total.minor_units() >= request.amount.minor_units()
            && (now..=latest).contains(&offer.ends.unix_millis());
        if !sound {
            // The person would confirm something else than what this module carries out.
            return Err(Fault::Damaged("offer"));
        }
        let row = CashRow {
            id: uuid(HoldId::new(&*self.parts.clock, &*self.parts.random).to_bytes()),
            party_id: party,
            wallet,
            currency: request.amount.currency().code().to_owned(),
            amount_minor: request.amount.minor_units(),
            total_minor: quote.total.minor_units(),
            quote_id: quote.quote_id.to_string(),
            movement_id: None,
            number: None,
            code_hash: None,
            ends_ms: offer.ends.unix_millis(),
            created_ms: now,
            asked_ms: None,
            state: "quoted".to_owned(),
            given_minor: None,
            money: "open".to_owned(),
            next_ms: offer.ends.unix_millis(),
        };
        let answer = PrepareCashResponse {
            order: row.view()?,
            quote: offer.quote,
        };
        transaction(&self.boundaries, ctx, "card.PrepareCash", move |tx| {
            let (once, row, answer) = (once.clone(), row.clone(), answer.clone());
            Box::pin(async move {
                if let Some(first) = once.answered(tx).await? {
                    return Ok(first);
                }
                tx.optional::<LockHolder>((&row.party_id,)).await?;
                may_order(tx, &row.party_id).await?;
                // An order that was never confirmed makes room for the new one.
                if let Some((open,)) = tx.optional::<OpenCash>((&row.party_id,)).await? {
                    let mut open = lock_order(tx, &open).await?;
                    open.end("cancelled", row.created_ms);
                    save_order(tx, &open).await?;
                }
                let text = serde_json::to_string(&row).map_err(|_| Fault::Damaged("order"))?;
                tx.run::<InsertCash>((&text,)).await?;
                once.answer(tx, answer).await
            })
        })
        .await
    }

    /// The code of an order whose money is reserved.
    pub(crate) async fn cash_code(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ShowCashCode>,
        request: ShowCashCodeRequest,
    ) -> Result<ShowCashCodeResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        let party = person(admitted)?.to_string();
        let id = request.order_id.as_str().to_owned();
        let code = self.code_of(&id, &once);
        let (first, of) = (once.clone(), id.clone());
        let found = transaction(&self.boundaries, ctx, "card.ShowCashCode", move |tx| {
            let (once, id, party) = (first.clone(), of.clone(), party.clone());
            Box::pin(async move {
                let shown = once.answered::<CardCashOrder>(tx).await?;
                if let Some(shown) = shown {
                    return Ok(Err(shown));
                }
                let row = lock_order(tx, &id).await?;
                if row.party_id != party {
                    return Err(not_found());
                }
                if row.state != "quoted" {
                    return Err(refused(CardError::CashOrderClosed));
                }
                Ok(Ok(row))
            })
        })
        .await?;
        let row = match found {
            Ok(row) => row,
            // The answer was lost, and the same request asks again.
            Err(order) => return Ok(coded(order, code)),
        };
        let movement = match self.parts.cash.cash_hold(&row.quote_id).await {
            Some(CashHold::Held(movement)) => movement,
            Some(CashHold::Waiting) => return Err(refused(CardError::CashNotReserved)),
            Some(CashHold::Over) => return Err(refused(CardError::CashOrderClosed)),
            None => return Err(down()),
        };
        let mark = self.code_mark(&id, &code);
        let mut random = [0; 32];
        self.parts.random.fill(&mut random);
        let (number, module) = (digits(&random, 9), self.clone());
        let order = transaction(&self.boundaries, ctx, "card.ShowCashCode", move |tx| {
            let (once, id, movement) = (once.clone(), id.clone(), movement.clone());
            let (mark, number, module) = (mark.clone(), number.clone(), module.clone());
            Box::pin(async move {
                if let Some(shown) = once.answered::<CardCashOrder>(tx).await? {
                    return Ok(shown);
                }
                let mut row = lock_order(tx, &id).await?;
                if row.state != "quoted" || row.ends_ms <= module.now_ms() {
                    return Err(refused(CardError::CashOrderClosed));
                }
                "ready".clone_into(&mut row.state);
                row.movement_id = Some(movement);
                row.number = Some(number);
                row.code_hash = Some(mark);
                save_order(tx, &row).await?;
                // The order is kept as the answer, never the code.
                once.answer(tx, row.view()?).await
            })
        })
        .await?;
        Ok(coded(order, code))
    }

    pub(crate) async fn cash_orders(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListCashOrders>,
        _: ListCashOrdersRequest,
    ) -> Result<ListCashOrdersResponse, Fault> {
        let party = person(admitted)?.to_string();
        let found = transaction(&self.boundaries, ctx, "card.ListCashOrders", move |tx| {
            let party = party.clone();
            Box::pin(async move { Ok(tx.all::<CashOrders>((&party,)).await?) })
        })
        .await?;
        let orders = found.into_iter().map(|(text,)| {
            let row: CashRow = serde_json::from_str(&text).map_err(|_| Fault::Damaged("order"))?;
            row.view()
        });
        Ok(ListCashOrdersResponse {
            orders: orders.collect::<Result<_, _>>()?,
        })
    }

    /// Ends an order until a machine has asked for it; the lock of the row decides (`CRD-085`).
    pub(crate) async fn cancel_cash_order(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::CancelCash>,
        request: CancelCashRequest,
    ) -> Result<CancelCashResponse, Fault> {
        let once = Once::of(admitted, &request.write())?;
        if let Some(first) = once.answered(tx).await? {
            return Ok(first);
        }
        let party = person(admitted)?.to_string();
        let mut row = lock_order(tx, request.order_id.as_str()).await?;
        if row.party_id != party {
            return Err(not_found());
        }
        match row.state.as_str() {
            "cancelled" => {}
            "quoted" | "ready" => {
                row.end("cancelled", self.now_ms());
                save_order(tx, &row).await?;
                tell_ended(tx, &row, "cancelled").await?;
            }
            _ => return Err(refused(CardError::CashOrderClosed)),
        }
        let order = row.view()?;
        once.answer(tx, CancelCashResponse { order }).await
    }
}

/// Refuses a second order while a code counts or a machine is giving cash.
async fn may_order(tx: &mut Tx<'_>, party: &str) -> Result<(), Fault> {
    let Some((open,)) = tx.optional::<OpenCash>((party,)).await? else {
        return Ok(());
    };
    if lock_order(tx, &open).await?.state == "quoted" {
        return Ok(());
    }
    Err(refused(CardError::CashOrderClosed))
}

fn coded(order: CardCashOrder, code: String) -> ShowCashCodeResponse {
    ShowCashCodeResponse {
        order,
        code: PersonalText::new(code),
    }
}

fn down() -> Fault {
    let after = core::time::Duration::from_secs(5);
    GeneralError::DependencyUnavailable { after }.into()
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    let digit = |four: u8| char::from_digit(u32::from(four), 16).unwrap_or('0');
    let pairs = bytes.iter().map(|b| [digit(b >> 4), digit(b & 15)]);
    pairs.flatten().collect()
}

/// So many decimal digits out of 32 random bytes; each step leaves at least 100 bits, so that
/// every digit is as likely as the others.
fn digits(random: &[u8; 32], count: usize) -> String {
    let (first, _) = random.split_at(16);
    let mut left = first
        .iter()
        .fold(0_u128, |all, b| all << 8 | u128::from(*b));
    let mut out = String::with_capacity(count);
    for _ in 0..count {
        let (rest, one) = (left.checked_div(10), left.checked_rem(10));
        let one = u32::try_from(one.unwrap_or(0)).unwrap_or(0);
        out.push(char::from_digit(one, 10).unwrap_or('0'));
        left = rest.unwrap_or(0);
    }
    out
}

/// A list of values for the database and its tests.
#[cfg(test)]
mod tests {
    use super::{digits, hex};

    // Verifies: CRD-081.
    #[test]
    fn a_code_has_its_digits_and_leading_zeros() {
        assert_eq!(digits(&[0; 32], 6), "000000");
        let mut one = [0; 32];
        one[15] = 42;
        assert_eq!(digits(&one, 6), "240000");
        assert_eq!(digits(&[255; 32], 9).len(), 9);
        assert_eq!(hex(&[0, 10, 255]), "000aff");
    }
}

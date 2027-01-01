// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the biller has to give after a payment (PMT-030 to PMT-034): its references and the
//! token of a prepaid purchase. It is asked for again until it comes; nothing is paid again.
//! The token leaves this module only towards the owner: in the answer to `GetToken` and in
//! the message to the owner's phone, never in an event, an alert or an error (PMT-036).

use core::time::Duration;

use kit_contract::{Admitted, Caller, Code, Decimal, Token, Wire};
use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::{BillerId, MovementId, PartyId};
use serde_json::Value;

use crate::fault::{Fault, not_found};
use crate::module::{PaymentModule, customer};
use crate::once::{Once, answer};
use crate::ports::{BillerPayment, Down, IssuedToken, Outside, Rules};
use crate::queries::{
    CountResend, MarkSent, MarkTold, MissingToken, NextAsk, PurgeTokens, ReadyToken, SealedOf,
    StoreRefs, TakeDue, TokenOf, Unsent, Untold,
};
use crate::records::{row, uuid};
use crate::{
    GetTokenRequest, GetTokenResponse, PaymentDeduction, PaymentError, PaymentEvent,
    PaymentTokenMissing, PaymentTokenReady, PaymentTokenState, SendTokenRequest, SendTokenResponse,
    op,
};

pub(crate) const NAME: &str = "payment.Collect";
const SEND: &str = "payment.SendToken";
/// The longest token that is taken from a biller.
const LONGEST: usize = 500;

/// A payment whose biller still has to be asked.
struct Due {
    id: RowId,
    party: PartyId,
    biller: String,
    movement: String,
    returns_token: bool,
    returns_receipt: bool,
    asks: i32,
    has_receipt: bool,
    paid_for: u64,
    token: Option<PaymentTokenState>,
}

impl Due {
    fn read(row: <TakeDue as kit_db::Query>::Row) -> Result<Self, Fault> {
        let (id, party, biller, movement, returns_token, returns_receipt, asks, has, age, token) =
            row;
        let token = token
            .map(|t| PaymentTokenState::of(&t).ok_or(Fault::Damaged("token state")))
            .transpose()?;
        Ok(Self {
            id,
            party: PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?,
            biller,
            movement: movement.ok_or(Fault::Damaged("movement"))?,
            returns_token,
            returns_receipt,
            asks,
            has_receipt: has,
            paid_for: u64::try_from(age).unwrap_or(0),
            token,
        })
    }

    /// When to ask again; none where nothing is left to ask for.
    fn next(&self, rules: &Rules, answered: bool, ready: bool, receipt: bool) -> Option<Duration> {
        let token_due = self.returns_token && !ready;
        let receipt_due = self.returns_receipt && !receipt;
        let daily = rules.token_missing_retry;
        if !token_due && (!receipt_due || !self.returns_token && self.paid_for > daily.as_secs()) {
            return (!answered && !self.returns_token).then_some(rules.token_then);
        }
        if token_due && self.paid_for >= rules.token_alert_age.as_secs() {
            return Some(daily);
        }
        let at = usize::try_from(self.asks.saturating_sub(1)).unwrap_or(0);
        Some(*rules.token_retries.get(at).unwrap_or(&rules.token_then))
    }
}

/// The token of an answer as it is stored.
struct Fit {
    token: String,
    units: Option<(String, String)>,
    deductions: String,
}

/// A token that can be kept and shown, with units and deductions that are whole and in the
/// currency of the payment. Anything else is not taken.
fn fit(issued: IssuedToken) -> Option<Fit> {
    let token_fits = !issued.token.is_empty()
        && issued.token.len() <= LONGEST
        && Token::parse(&issued.token).is_ok();
    let units_fit = issued.units.as_ref().is_none_or(|(units, unit)| {
        Decimal::parse(units).is_ok() && !units.starts_with('-') && Code::parse(unit).is_ok()
    });
    let taken = issued
        .deductions
        .iter()
        .all(|d| d.amount.minor_units() >= 0);
    let deductions: Vec<Value> = issued.deductions.iter().map(Wire::write).collect();
    let deductions = Value::Array(deductions).to_string();
    (token_fits && units_fit && taken && deductions.len() <= 4096).then_some(Fit {
        token: issued.token,
        units: issued.units,
        deductions,
    })
}

fn seconds(duration: Duration) -> i64 {
    i64::try_from(duration.as_secs()).unwrap_or(i64::MAX)
}

fn deductions(stored: Option<&str>) -> Result<Vec<PaymentDeduction>, Fault> {
    let damaged = || Fault::Damaged("deductions");
    let Some(stored) = stored else {
        return Ok(Vec::new());
    };
    let values: Vec<Value> = serde_json::from_str(stored).map_err(|_| damaged())?;
    values
        .into_iter()
        .map(|v| PaymentDeduction::accept(v).map_err(|_| damaged()))
        .collect()
}

impl<O: Outside> PaymentModule<O> {
    /// Asks the billers for what confirmed payments still wait for, tells the customers, and
    /// removes tokens past `payment.tokenRetention`. To be called by a timer; how many
    /// payments were asked about.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn collect_payments(
        &self,
        ctx: &mut Context,
        limit: u16,
    ) -> Result<usize, kit_contract::Refusal<PaymentError>> {
        let limit = i64::from(limit.clamp(1, 100));
        let lease = seconds(self.rules().token_then);
        self.boundaries.step_boundary(Boundary::new(
            NAME,
            "collect_payments",
            Moment::BeforeChange,
        ));
        let taken = ctx
            .transaction_boxed(Cause::operation(NAME), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.take::<TakeDue>((limit, lease)).await?) })
            })
            .await?;
        let count = taken.len();
        for row in taken {
            self.collect_one(ctx, Due::read(row)?).await?;
        }
        self.send_waiting(ctx, limit).await?;
        self.send_results(ctx, limit).await?;
        self.boundaries.step_boundary(Boundary::new(
            NAME,
            "collect_payments",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(NAME), |tx| {
            Box::pin(async move { Ok::<_, Fault>(tx.run::<PurgeTokens>((limit,)).await?) })
        })
        .await?;
        Ok(count)
    }

    /// The answer of the biller for exactly this movement, or none.
    async fn payment_of(&self, due: &Due) -> Option<BillerPayment> {
        let rules = self.rules();
        let call = self.outside.get_payment(&due.movement);
        let found = tokio::time::timeout(rules.lookup_timeout, call).await;
        let found = found.ok().and_then(Result::ok).flatten()?;
        if found.movement_id != due.movement {
            self.outside.alert("biller_payment_does_not_fit").await;
            return None;
        }
        Some(found)
    }

    async fn collect_one(&self, ctx: &mut Context, due: Due) -> Result<(), Fault> {
        let answered = self.payment_of(&due).await;
        let heard = answered.is_some();
        let (mut receipt, mut ready) =
            (due.has_receipt, due.token == Some(PaymentTokenState::Ready));
        if let Some(payment) = answered {
            receipt |= self.store_refs(ctx, &due, &payment).await?;
            if let Some(issued) = payment.token.filter(|_| due.returns_token) {
                match fit(issued) {
                    Some(fit) => {
                        self.store_token(ctx, &due, &fit).await?;
                        ready = true;
                    }
                    None => self.outside.alert("biller_token_refused").await,
                }
            }
        }
        let rules = self.rules();
        let late = due.returns_token && !ready && due.paid_for >= rules.token_alert_age.as_secs();
        if late && due.token == Some(PaymentTokenState::Awaited) {
            self.miss(ctx, &due).await?;
        }
        let next = due.next(&rules, heard, ready, receipt).map(seconds);
        let id = due.id;
        self.boundaries
            .step_boundary(Boundary::new(NAME, "collect_one", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(NAME), |tx| {
            Box::pin(async move { Ok::<_, Fault>(tx.run::<NextAsk>((id, next)).await?) })
        })
        .await?;
        Ok(())
    }

    /// Keeps the references of the biller, once; whether a receipt number came.
    async fn store_refs(
        &self,
        ctx: &mut Context,
        due: &Due,
        payment: &BillerPayment,
    ) -> Result<bool, Fault> {
        let text = |t: &Option<String>| {
            t.clone()
                .filter(|t| !t.is_empty() && t.len() <= LONGEST && Token::parse(t).is_ok())
        };
        let (reference, receipt) = (
            text(&payment.biller_ref),
            text(&payment.official_receipt_no),
        );
        let came = receipt.is_some();
        if reference.is_some() || came {
            let id = due.id;
            let (reference, receipt) = (reference.as_deref(), receipt.as_deref());
            self.boundaries
                .step_boundary(Boundary::new(NAME, "store_refs", Moment::BeforeChange));
            ctx.transaction_boxed(Cause::operation(NAME), |tx| {
                Box::pin(async move {
                    Ok::<_, Fault>(tx.run::<StoreRefs>((id, reference, receipt)).await?)
                })
            })
            .await?;
        }
        Ok(came)
    }

    /// Seals and stores the token and tells that it is ready. A second, other token for the
    /// same payment is not taken: the first stays and staff is told.
    async fn store_token(&self, ctx: &mut Context, due: &Due, fit: &Fit) -> Result<(), Fault> {
        let id = due.id;
        let sealed = self.seal.seal(id.as_bytes(), &fit.token)?;
        let keep = seconds(self.rules().token_retention);
        let purchase = uuid(*id.as_bytes())?;
        let movement = MovementId::parse(&due.movement).map_err(|_| Fault::Damaged("movement"))?;
        let (sealed, purchase) = (sealed.as_slice(), &purchase);
        self.boundaries
            .step_boundary(Boundary::new(NAME, "store_token", Moment::BeforeChange));
        let added = ctx
            .transaction_boxed(Cause::operation(NAME), |tx| {
                Box::pin(async move {
                    let units = fit.units.as_ref();
                    let params = (
                        id,
                        sealed,
                        units.map(|u| u.0.as_str()),
                        units.map(|u| u.1.as_str()),
                        fit.deductions.as_str(),
                        keep,
                    );
                    let added = tx.run::<ReadyToken>(params).await?;
                    if added > 0 {
                        let event = PaymentEvent::TokenReady(PaymentTokenReady {
                            party_id: due.party,
                            purchase_id: purchase.clone(),
                            movement_id: movement,
                        });
                        kit_events::write(tx, purchase.as_str(), &event).await?;
                    }
                    Ok::<_, Fault>(added)
                })
            })
            .await?;
        if added == 0
            && self
                .stored_token(ctx, id)
                .await?
                .is_some_and(|t| t != fit.token)
        {
            self.outside.alert("biller_two_tokens").await;
        }
        Ok(())
    }

    async fn stored_token(&self, ctx: &mut Context, id: RowId) -> Result<Option<String>, Fault> {
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<SealedOf>((id,)).await?) })
            })
            .await?;
        let sealed = found.and_then(|(sealed,)| sealed);
        sealed
            .map(|s| self.seal.open(id.as_bytes(), &s))
            .transpose()
    }

    async fn miss(&self, ctx: &mut Context, due: &Due) -> Result<(), Fault> {
        let id = due.id;
        let purchase = uuid(*id.as_bytes())?;
        let event = PaymentEvent::TokenMissing(PaymentTokenMissing {
            party_id: due.party,
            purchase_id: purchase.clone(),
            biller_id: BillerId::parse(&due.biller).map_err(|_| Fault::Damaged("biller"))?,
            movement_id: MovementId::parse(&due.movement)
                .map_err(|_| Fault::Damaged("movement"))?,
        });
        let (event, purchase) = (&event, purchase.as_str());
        self.boundaries
            .step_boundary(Boundary::new(NAME, "miss", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(NAME), |tx| {
            Box::pin(async move {
                if tx.run::<MissingToken>((id,)).await? > 0 {
                    kit_events::write(tx, purchase, event).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// The token to the verified phone of its owner; false where it did not go.
    async fn message_token(
        &self,
        party: &str,
        purchase: &str,
        token: &str,
        key: [u8; 16],
    ) -> Result<bool, Fault> {
        let phones = self.outside.phones(party).await?;
        let Some(number) = phones.first() else {
            return Ok(false);
        };
        let sent = self.outside.send_token(party, number, purchase, token, key);
        Ok(sent.await.is_ok())
    }

    /// Messages that did not go yet: a ready token and the word that one is late. The key of
    /// a message is that of the purchase, so one that is tried again is one message.
    async fn send_waiting(&self, ctx: &mut Context, limit: i64) -> Result<(), Fault> {
        let (ready, late) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let ready = rx.all::<Unsent>((limit,)).await?;
                    Ok::<_, Fault>((ready, rx.all::<Untold>((limit,)).await?))
                })
            })
            .await?;
        for (id, party, sealed) in ready {
            let Some(sealed) = sealed else { continue };
            let token = self.seal.open(id.as_bytes(), &sealed)?;
            let purchase = uuid(*id.as_bytes())?;
            let key = self.keys.short("token message", &[id.as_bytes()]);
            if self
                .message_token(&party, purchase.as_str(), &token, key)
                .await?
            {
                self.boundaries.step_boundary(Boundary::new(
                    NAME,
                    "send_waiting",
                    Moment::BeforeChange,
                ));
                ctx.transaction_boxed(Cause::operation(NAME), |tx| {
                    Box::pin(async move { Ok::<_, Fault>(tx.run::<MarkSent>((id,)).await?) })
                })
                .await?;
            }
        }
        for (id, party) in late {
            let purchase = uuid(*id.as_bytes())?;
            let key = self.keys.short("token late", &[id.as_bytes()]);
            let told = self.outside.token_late(&party, purchase.as_str(), key);
            if told.await.is_ok() {
                self.boundaries.step_boundary(Boundary::new(
                    NAME,
                    "send_waiting",
                    Moment::BeforeChange,
                ));
                ctx.transaction_boxed(Cause::operation(NAME), |tx| {
                    Box::pin(async move { Ok::<_, Fault>(tx.run::<MarkTold>((id,)).await?) })
                })
                .await?;
            }
        }
        Ok(())
    }

    /// The purchase with its token, for staff or its owner.
    async fn token_of<D: kit_contract::Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<D>,
        purchase: &str,
    ) -> Result<<TokenOf as kit_db::Query>::Row, Fault> {
        let owner = match admitted.principal().caller() {
            Caller::Staff => None,
            _ => Some(customer(admitted)?),
        };
        let id = row(purchase)?;
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<TokenOf>((id,)).await?) })
            })
            .await?;
        let found = found.ok_or_else(not_found)?;
        if owner.is_some_and(|party| party != found.0) {
            return Err(not_found());
        }
        Ok(found)
    }

    pub(crate) async fn read_token(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetToken>,
        request: GetTokenRequest,
    ) -> Result<GetTokenResponse, Fault> {
        let purchase = request.purchase_id.as_str();
        let (.., held, sealed, units, unit_word, listed) =
            self.token_of(ctx, admitted, purchase).await?;
        let held = held.ok_or_else(not_found)?;
        let state = PaymentTokenState::of(&held).ok_or(Fault::Damaged("token state"))?;
        let id = row(purchase)?;
        let token = sealed
            .map(|s| self.seal.open(id.as_bytes(), &s))
            .transpose()?
            .map(|t| Token::parse(&t).map_err(|_| Fault::Damaged("token")))
            .transpose()?;
        let units = units.map(|u| Decimal::parse(&u).map_err(|_| Fault::Damaged("units")));
        let unit = unit_word.map(|u| crate::records::code(&u));
        Ok(GetTokenResponse {
            state,
            token,
            units: units.transpose()?,
            unit: unit.transpose()?,
            deductions: deductions(listed.as_deref())?,
        })
    }

    pub(crate) async fn resend_token(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SendToken>,
        request: SendTokenRequest,
    ) -> Result<SendTokenResponse, Fault> {
        let purchase = request.purchase_id.as_str();
        let found = self.token_of(ctx, admitted, purchase).await?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = self.begin(ctx, &once, SEND).await? {
            return answer(&first);
        }
        let (party, state, returns_token, token_state, sealed, ..) = found;
        let ready = token_state.as_deref() == Some(PaymentTokenState::Ready.code());
        let Some(sealed) = sealed.filter(|_| ready) else {
            let coming =
                returns_token && !ready && matches!(state.as_str(), "submitted" | "succeeded");
            return Err(if coming {
                PaymentError::TokenNotReady.into()
            } else {
                not_found()
            });
        };
        let id = row(purchase)?;
        let token = self.seal.open(id.as_bytes(), &sealed)?;
        let remaining = self
            .count_resend(ctx, id, once.derive(&self.keys, "resend"))
            .await?;
        let key = once.derive(&self.keys, "resend message");
        if !self.message_token(&party, purchase, &token, key).await? {
            return Err(Down.into());
        }
        let response = SendTokenResponse {
            purchase_id: request.purchase_id,
            resends_left: remaining,
        };
        let text = response.write().to_string();
        let (once, text) = (&once, text.as_str());
        self.boundaries
            .step_boundary(Boundary::new(SEND, "resend_token", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(SEND), |tx| {
            Box::pin(async move { once.keep(tx, text).await })
        })
        .await?;
        Ok(response)
    }

    /// Counts against `payment.tokenResendLimit`; what is left after this one.
    async fn count_resend(
        &self,
        ctx: &mut Context,
        purchase: RowId,
        key: [u8; 16],
    ) -> Result<u32, Fault> {
        let limit = i32::try_from(self.rules().resends_per_day).unwrap_or(0);
        let key = RowId::new(key);
        self.boundaries
            .step_boundary(Boundary::new(SEND, "count_resend", Moment::BeforeChange));
        let left = ctx
            .transaction_boxed(Cause::operation(SEND), |tx| {
                Box::pin(async move {
                    let left = tx.all::<CountResend>((purchase, key, limit)).await?;
                    Ok::<_, Fault>(left.first().map_or(-1, |(left,)| *left))
                })
            })
            .await?;
        u32::try_from(left).map_err(|_| Fault::Own(PaymentError::ResendLimit))
    }
}

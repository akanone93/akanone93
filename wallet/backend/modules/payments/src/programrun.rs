// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Payments that a program has signed (PMT-101 to PMT-106). One order of a program is one
//! payment: it is stored before anything is asked for, and every later step carries a key that
//! comes from it, so a crash or a repeat never pays twice. Above the amount that the person has
//! chosen the program pays nothing: the person gets one quote for the payment and approves it
//! like any other.

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use kit_contract::{Admitted, Base64, ProgramOrder, UuidText};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, MandateId, MerchantId, PartyId, WalletId};
use kit_money::Money;

use crate::check::stored;
use crate::fault::{Fault, not_found};
use crate::module::{PaymentModule, customer};
use crate::once::{Once, answer};
use crate::pay::verify;
use crate::ports::{MovementNews, Outside, QuoteAsk, RunAsk, RunRefusal, RunSent, SignedOrder};
use crate::queries::{
    EndProgramPayment, InsertProgramPayment, LockProgram, NextExecution, ProgramAccepted,
    ProgramKey, ProgramOrderRow, ProgramQuoted, ProgramWork, TakeProgramPayments,
};
use crate::records::{code, row, uuid};
use crate::{
    AnswerProgramPaymentRequest, AnswerProgramPaymentResponse, PayByProgramRequest,
    PayByProgramResponse, PaymentError, PaymentEvent, PaymentProgramAsked, PaymentProgramPaid,
    PaymentProgramPaymentState, PaymentProgramRefused, PaymentSource, op,
};

const PAY: &str = "payment.PayByProgram";
const ANSWER: &str = "payment.AnswerProgramPayment";

/// Whether this key has signed exactly these bytes.
fn signed(key: &[u8], statement: &str, signature: &[u8]) -> bool {
    signature.len() == 64
        && UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, key)
            .verify(statement.as_bytes(), signature)
            .is_ok()
}

/// A payment as it stands.
struct Work {
    id: RowId,
    party: String,
    mandate: String,
    order: RowId,
    merchant: String,
    amount: Money,
    until: String,
    signature: String,
    execution: Option<i32>,
    state: String,
    quote: Option<String>,
    source: PaymentSource,
    /// Whether the person can still answer, where the person decides.
    open: bool,
    /// Whether the program may still pay.
    active: bool,
}

fn source(kind: &str, id: &str) -> Result<PaymentSource, Fault> {
    let wrong = || Fault::Damaged("source");
    Ok(if kind == "wallet" {
        PaymentSource::WalletId(WalletId::parse(id).map_err(|_| wrong())?)
    } else {
        PaymentSource::AccountId(UuidText::parse(id).map_err(|_| wrong())?)
    })
}

async fn work(
    tx: &mut kit_db::Rx<'_>,
    id: RowId,
    party: Option<&str>,
) -> Result<Option<Work>, Fault> {
    let Some(found) = tx.optional::<ProgramWork>((id, party)).await? else {
        return Ok(None);
    };
    let (party, mandate, order, merchant, amount, currency, until, signature, execution, ..) =
        &found;
    let (.., state, quote, kind, from, open, active) = &found;
    Ok(Some(Work {
        id,
        party: party.clone(),
        mandate: mandate.clone(),
        order: *order,
        merchant: merchant.clone(),
        amount: stored(currency, *amount)?,
        until: until.clone(),
        signature: signature.clone(),
        execution: *execution,
        state: state.clone(),
        quote: quote.clone(),
        source: source(kind, from)?,
        open: open.unwrap_or(false),
        active: *active,
    }))
}

impl Work {
    /// The payment as `movement` is asked for it.
    fn ask(&self) -> Result<QuoteAsk, Fault> {
        Ok(QuoteAsk {
            movement_type: "merchant_payment",
            source: self.source.clone(),
            biller_id: self.merchant.clone(),
            target_ref: String::new(),
            purchase_id: uuid(*self.id.as_bytes())?.as_str().to_owned(),
            amount: self.amount,
            tip: None,
            shop: None,
            counter: None,
        })
    }

    /// The same under the mandate, with what the program has signed.
    fn run(&self) -> Result<RunAsk, Fault> {
        let execution = self.execution.and_then(|nth| u32::try_from(nth).ok());
        Ok(RunAsk {
            party_id: self.party.clone(),
            mandate_id: self.mandate.clone(),
            execution: execution.ok_or(Fault::Damaged("execution"))?,
            quote: self.ask()?,
            order: Some(SignedOrder {
                order_id: uuid(*self.order.as_bytes())?,
                until: Instant::parse(&self.until).map_err(|_| Fault::Damaged("until"))?,
                signature: Base64::parse(&self.signature)
                    .map_err(|_| Fault::Damaged("signature"))?,
            }),
        })
    }
}

/// Tells the person of a payment that is decided.
async fn told(tx: &mut Tx<'_>, id: RowId, reason: Option<&str>) -> Result<(), Fault> {
    let found = tx.optional::<ProgramWork>((id, None)).await?;
    let (party, mandate, _, merchant, amount, currency, ..) =
        found.ok_or(Fault::Damaged("payment"))?;
    let payment_id = uuid(*id.as_bytes())?;
    let mandate_id = MandateId::parse(&mandate).map_err(|_| Fault::Damaged("mandate"))?;
    let party_id = PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?;
    let merchant_id = MerchantId::parse(&merchant).map_err(|_| Fault::Damaged("merchant"))?;
    let amount = stored(&currency, amount)?;
    let subject = payment_id.as_str().to_owned();
    let event = match reason {
        Some(reason) => PaymentEvent::ProgramRefused(PaymentProgramRefused {
            payment_id,
            mandate_id,
            party_id,
            merchant_id,
            amount,
            reason: code(reason)?,
        }),
        None => PaymentEvent::ProgramPaid(PaymentProgramPaid {
            payment_id,
            mandate_id,
            party_id,
            merchant_id,
            amount,
        }),
    };
    kit_events::write(tx, &subject, &event).await?;
    Ok(())
}

/// Refuses a payment that stands in this state, and tells the person; whether it stood there.
pub(crate) async fn refuse_payment(
    tx: &mut Tx<'_>,
    id: RowId,
    from: &str,
    reason: &str,
) -> Result<bool, Fault> {
    let params = (id, from, "refused", Some(reason));
    let ended = tx.run::<EndProgramPayment>(params).await? == 1;
    if ended {
        told(tx, id, Some(reason)).await?;
    }
    Ok(ended)
}

/// What the request of a program names.
struct Order<'a> {
    request: &'a PayByProgramRequest,
    id: RowId,
    number: RowId,
    mandate: String,
    merchant: String,
}

/// Stores the order, or finds it; the payment and whether it is new. A mandate that does not
/// allow it and a mandate that does not exist look the same.
async fn store_order(
    tx: &mut Tx<'_>,
    order: &Order<'_>,
    (today, counts, answer_time): (&str, bool, i64),
) -> Result<RowId, Fault> {
    let refused = || Fault::Own(PaymentError::ProgramNotAllowed);
    let (mandate, merchant) = (order.mandate.as_str(), order.merchant.as_str());
    let (amount, currency) = (
        order.request.amount.minor_units(),
        order.request.amount.currency(),
    );
    let asked = (mandate, today, merchant, currency.code(), amount);
    let allowed = tx.optional::<LockProgram>(asked).await?;
    let known = tx.optional::<ProgramOrderRow>((mandate, order.number));
    if let Some((id, shop, units, of, ..)) = known.await? {
        let same = (shop.as_str(), units, of.as_str()) == (merchant, amount, currency.code());
        return if same {
            Ok(id)
        } else {
            Err(Fault::General(GeneralError::KeyReused))
        };
    }
    let (party, asks) = allowed.filter(|_| counts).ok_or_else(refused)?;
    let execution = if asks {
        None
    } else {
        let next = tx.optional::<NextExecution>((mandate,)).await?;
        Some(next.ok_or_else(refused)?.0)
    };
    let until = order.request.until.to_string();
    let params = (
        order.id,
        mandate,
        order.number,
        merchant,
        amount,
        currency.code(),
        until.as_str(),
        order.request.signature.as_str(),
        execution,
        asks.then_some(answer_time),
    );
    let stored = tx.optional::<InsertProgramPayment>(params).await?;
    let (answer_until,) = stored.ok_or(PaymentError::ProgramWaits)?;
    if let Some(answer_until) = answer_until {
        let payment_id = uuid(*order.id.as_bytes())?;
        let subject = payment_id.as_str().to_owned();
        let event = PaymentEvent::ProgramAsked(PaymentProgramAsked {
            payment_id,
            mandate_id: order.request.mandate_id,
            party_id: PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?,
            merchant_id: order.request.merchant_id,
            amount: order.request.amount,
            answer_until: Instant::parse(&answer_until).map_err(|_| Fault::Damaged("until"))?,
        });
        kit_events::write(tx, &subject, &event).await?;
    }
    Ok(order.id)
}

fn state_of(word: &str) -> Result<PaymentProgramPaymentState, Fault> {
    PaymentProgramPaymentState::of(word).ok_or(Fault::Damaged("state"))
}

impl<O: Outside> PaymentModule<O> {
    pub(crate) async fn pay_as_program(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PayByProgram>,
        request: PayByProgramRequest,
    ) -> Result<PayByProgramResponse, Fault> {
        let refused = || Fault::Own(PaymentError::ProgramNotAllowed);
        let rules = self.rules();
        let once = Once::of(&self.keys, admitted, &request)?;
        let (mandate, now) = (request.mandate_id.to_string(), self.clock.now());
        let named = mandate.as_str();
        let key = ctx
            .read_boxed(|rx| Box::pin(async move { rx.optional::<ProgramKey>((named,)).await }))
            .await?;
        let statement = ProgramOrder {
            mandate: request.mandate_id,
            merchant: request.merchant_id,
            amount: request.amount,
            order: &request.order_id,
            until: request.until,
        };
        let signature = request.signature.bytes();
        // The same answer for a mandate that is not there and for a signature that is wrong.
        let known = key.is_some_and(|(key,)| signed(&key, &statement.statement(), &signature));
        if !known || rules.programs_max == 0 || request.amount.minor_units() <= 0 {
            return Err(refused());
        }
        if let Some(first) = self.begin(ctx, &once, PAY).await? {
            return answer(&first);
        }
        let parts: [&[u8]; 2] = [named.as_bytes(), request.order_id.as_str().as_bytes()];
        let order = Order {
            id: row(uuid(self.keys.short("program payment", &parts))?.as_str())?,
            number: row(request.order_id.as_str())?,
            merchant: request.merchant_id.to_string(),
            mandate: mandate.clone(),
            request: &request,
        };
        let wait = i64::try_from(rules.program_answer_time.as_secs()).unwrap_or(900);
        let bounds = (rules.today.as_str(), statement.counts(now), wait);
        self.boundaries
            .step_boundary(Boundary::new(PAY, "store_order", Moment::BeforeChange));
        let id = ctx
            .transaction_boxed(Cause::operation(PAY), |tx| {
                let order = &order;
                Box::pin(async move { store_order(tx, order, bounds).await })
            })
            .await?;
        self.carry(ctx, id).await?;
        let (state, reason) = self.stands(ctx, &mandate, order.number).await?;
        let response = PayByProgramResponse {
            payment_id: uuid(*id.as_bytes())?,
            state: state_of(&state)?,
            reason: reason.as_deref().map(code).transpose()?,
        };
        self.keep_answer(ctx, &once, PAY, &response).await?;
        Ok(response)
    }

    async fn stands(
        &self,
        ctx: &mut Context,
        mandate: &str,
        number: RowId,
    ) -> Result<(String, Option<String>), Fault> {
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.optional::<ProgramOrderRow>((mandate, number)).await })
            })
            .await?;
        let (.., state, reason) = found.ok_or(Fault::Damaged("order"))?;
        Ok((state, reason))
    }

    async fn work_at(
        &self,
        ctx: &mut Context,
        id: RowId,
        party: Option<&str>,
    ) -> Result<Option<Work>, Fault> {
        ctx.read_boxed(|rx| Box::pin(async move { work(rx, id, party).await }))
            .await
    }

    /// Takes payments of programs further that are on their way, and ends those to which nobody
    /// has answered. To be called by a timer, also by several at once; how many were looked at.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn run_programs(
        &self,
        ctx: &mut Context,
        limit: u16,
    ) -> Result<usize, kit_contract::Refusal<PaymentError>> {
        let limit = i64::from(limit.clamp(1, 100));
        self.boundaries
            .step_boundary(Boundary::new(PAY, "run_programs", Moment::BeforeChange));
        let taken = ctx
            .transaction_boxed(Cause::operation(PAY), |tx| {
                Box::pin(
                    async move { Ok::<_, Fault>(tx.take::<TakeProgramPayments>((limit,)).await?) },
                )
            })
            .await?;
        for (id,) in &taken {
            match Box::pin(self.carry(ctx, *id)).await {
                Ok(()) | Err(Fault::Own(_) | Fault::Damaged(_) | Fault::General(_)) => {}
                Err(fault) => return Err(fault.into()),
            }
        }
        Ok(taken.len())
    }

    /// Takes one payment as far as it goes now. What is not known stays open for the next pass.
    async fn carry(&self, ctx: &mut Context, id: RowId) -> Result<(), Fault> {
        let work = self.work_at(ctx, id, None).await?;
        let work = work.ok_or(Fault::Damaged("payment"))?;
        match work.state.as_str() {
            "waiting" if !work.open => self.ends(ctx, &work, Some("no_answer")).await,
            "accepted" => self.settle(ctx, &work, None).await,
            "sending" => self.send_order(ctx, work).await,
            _ => Ok(()),
        }
    }

    /// Ends a payment in the state in which it was read: paid, or refused for a reason.
    async fn ends(&self, ctx: &mut Context, work: &Work, why: Option<&str>) -> Result<(), Fault> {
        let (id, from) = (work.id, work.state.as_str());
        self.boundaries
            .step_boundary(Boundary::new(PAY, "ends", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(PAY), |tx| {
            Box::pin(async move {
                if let Some(reason) = why {
                    refuse_payment(tx, id, from, reason).await?;
                } else if tx
                    .run::<EndProgramPayment>((id, from, "paid", None))
                    .await?
                    == 1
                {
                    told(tx, id, None).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Asks for the quote under the mandate, hands it in and looks what became of it.
    async fn send_order(&self, ctx: &mut Context, mut work: Work) -> Result<(), Fault> {
        let (ask, name) = (work.run()?, *work.id.as_bytes());
        if work.quote.is_none() {
            if !work.active {
                return self.ends(ctx, &work, Some("ended")).await;
            }
            let key = self.keys.short("program quote", &[&name]);
            let quoted = match self.outside.quote_run(key, &ask).await {
                Ok(quoted) => quoted,
                Err(RunRefusal::NoAnswer) => return Ok(()),
                Err(RunRefusal::Unfunded) => {
                    return self.ends(ctx, &work, Some("no_funds")).await;
                }
                Err(RunRefusal::Refused | RunRefusal::Stopped) => {
                    return self.ends(ctx, &work, Some("refused")).await;
                }
            };
            verify(&quoted, &ask.quote)?;
            work.quote = Some(quoted.quote.quote_id.to_string());
            self.hold_quote(ctx, &work).await?;
        }
        let quote = work.quote.as_deref().ok_or(Fault::Damaged("quote"))?;
        let key = self.keys.short("program send", &[&name]);
        let sent = self.outside.submit_run(key, &ask, quote).await;
        self.settle(ctx, &work, Some(sent)).await
    }

    async fn hold_quote(&self, ctx: &mut Context, work: &Work) -> Result<(), Fault> {
        let (id, quote) = (work.id, work.quote.as_deref().unwrap_or_default());
        self.boundaries
            .step_boundary(Boundary::new(PAY, "hold_quote", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(PAY), |tx| {
            Box::pin(async move { Ok::<_, Fault>(tx.run::<ProgramQuoted>((id, quote)).await?) })
        })
        .await?;
        Ok(())
    }

    /// Takes over what `movement` holds of the quote: only a final word ends the payment.
    async fn settle(
        &self,
        ctx: &mut Context,
        work: &Work,
        sent: Option<RunSent>,
    ) -> Result<(), Fault> {
        let quote = work.quote.as_deref().ok_or(Fault::Damaged("quote"))?;
        let standing = self.outside.standing(quote).await?;
        let reason = match (standing.movement, sent) {
            (Some((_, MovementNews::Completed)), _) => None,
            (Some((_, MovementNews::Failed)), _) => Some("failed"),
            (Some((_, MovementNews::Cancelled)), _) => Some("cancelled"),
            // Nobody else hands this quote in, and the same key is refused again.
            (None, Some(RunSent::Unfunded)) => Some("no_funds"),
            (Some((_, MovementNews::Refused)), _)
            | (None, Some(RunSent::Refused | RunSent::Stopped)) => Some("refused"),
            (Some((_, MovementNews::Started)), _) | (None, Some(RunSent::Taken)) => return Ok(()),
            (None, _) if standing.may_follow => return Ok(()),
            (Some((_, MovementNews::Expired)), _) | (None, Some(RunSent::Unknown)) => {
                Some("expired")
            }
            (None, None) => Some("not_approved"),
        };
        self.ends(ctx, work, reason).await
    }

    pub(crate) async fn answer_the_program(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerProgramPayment>,
        request: AnswerProgramPaymentRequest,
    ) -> Result<AnswerProgramPaymentResponse, Fault> {
        let party = customer(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = self.begin(ctx, &once, ANSWER).await? {
            return answer(&first);
        }
        let id = row(request.payment_id.as_str())?;
        let work = self.work_at(ctx, id, Some(&party)).await?;
        let work = work.ok_or_else(not_found)?;
        let closed = || Fault::Own(PaymentError::ProgramPaymentClosed);
        let quote = if request.accept {
            let open = match work.state.as_str() {
                "waiting" => work.open,
                state => state == "accepted",
            };
            if !open {
                return Err(closed());
            }
            // One payment has one quote, whoever asks for it and however often.
            let key = self
                .keys
                .short("program accept", &[work.id.as_bytes().as_slice()]);
            let ask = work.ask()?;
            let quoted = self.outside.quote(admitted, key, &ask).await?;
            verify(&quoted, &ask)?;
            let name = quoted.quote.quote_id.to_string();
            let same = work.quote.as_deref().is_none_or(|held| held == name);
            if !same || !self.accepted(ctx, id, &name).await? {
                return Err(closed());
            }
            Some(quoted.quote)
        } else {
            if !self.declined(ctx, id).await? {
                return Err(closed());
            }
            None
        };
        let payment = self.program_payment(ctx, &party, id).await?;
        let response = AnswerProgramPaymentResponse { payment, quote };
        self.keep_answer(ctx, &once, ANSWER, &response).await?;
        Ok(response)
    }

    /// Ties the quote to the payment, if it waits for the person still or has this quote.
    async fn accepted(&self, ctx: &mut Context, id: RowId, quote: &str) -> Result<bool, Fault> {
        self.boundaries
            .step_boundary(Boundary::new(ANSWER, "accepted", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(ANSWER), |tx| {
            Box::pin(async move {
                if tx.run::<ProgramAccepted>((id, quote)).await? == 1 {
                    return Ok(true);
                }
                let found = tx.optional::<ProgramWork>((id, None)).await?;
                let (.., state, held, _, _, _, _) = found.ok_or(Fault::Damaged("payment"))?;
                Ok::<_, Fault>(state == "accepted" && held.as_deref() == Some(quote))
            })
        })
        .await
    }

    async fn declined(&self, ctx: &mut Context, id: RowId) -> Result<bool, Fault> {
        self.boundaries
            .step_boundary(Boundary::new(ANSWER, "declined", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(ANSWER), |tx| {
            Box::pin(async move { refuse_payment(tx, id, "waiting", "declined").await })
        })
        .await
    }
}

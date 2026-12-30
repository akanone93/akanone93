// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Top-up of a wallet by an outside card (`CRD-075`, `CRD-076`). The limits stand before any
//! money moves; the wallet is credited only after an enquiry that confirms the payment.

use kit_contract::Admitted;
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use kit_ids::{HoldId, PartyId};
use kit_money::Money;
use serde_json::json;

use crate::authorise::local_day;
use crate::module::{CardModule, clean, person, transaction};
use crate::ports::Said;
use crate::queries::{InsertTopUp, LockHolder, OpenTopUps, ReadTopUp, SaveTopUp, TopUpSums};
use crate::reversal::{amount_of, uuid};
use crate::store::{Fault, Once, message, not_found, refused};
use crate::{CardError, PrepareTopUpRequest, PrepareTopUpResponse, op};

/// The outside card as the component of the processor read it. It holds a name, so it has no
/// `Debug`.
#[derive(Clone)]
pub struct OutsideCard {
    /// The reference of the card at the processor, never its number.
    pub reference: String,
    /// The name on the card.
    pub holder_name: String,
}

struct TopUp {
    holder: String,
    wallet: String,
    currency: String,
    amount: i64,
    fee: i64,
    state: String,
}

async fn read_topup(tx: &mut Tx<'_>, id: &str) -> Result<TopUp, Fault> {
    let found = tx.optional::<ReadTopUp>((id,)).await?;
    let (holder, wallet, currency, amount, fee, state) = found.ok_or_else(not_found)?;
    Ok(TopUp {
        holder,
        wallet,
        currency,
        amount,
        fee,
        state,
    })
}

/// A name without regard to case and spacing.
fn plain(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

impl CardModule {
    /// The start of the day of the institution in which `now` lies, to the hour.
    fn day_start(&self, now: i64) -> Result<i64, Fault> {
        let zone = self.settings().time_zone;
        let today = local_day(&zone, now)?;
        let mut start = now;
        for _ in 0..100 {
            let earlier = start.saturating_sub(900_000);
            if local_day(&zone, earlier)? != today {
                break;
            }
            start = earlier;
        }
        // Up to a quarter of an hour of the day before counts too: the stricter side.
        Ok(start.saturating_sub(900_000))
    }

    pub(crate) async fn prepare_topup(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareTopUp>,
        request: PrepareTopUpRequest,
    ) -> Result<PrepareTopUpResponse, Fault> {
        let written = clean(&request)?;
        let once = Once::of(admitted, &written)?;
        let party = person(admitted)?.to_string();
        let first = once.clone();
        let stored = transaction(&self.boundaries, ctx, "card.PrepareTopUp", move |tx| {
            let once = first.clone();
            Box::pin(async move { once.answered::<PrepareTopUpResponse>(tx).await })
        })
        .await?;
        if let Some(first) = stored {
            return Ok(first);
        }
        let wallet = request.wallet_id.to_string();
        let funding = self.parts.products.funding(&wallet).await;
        let funding = funding.filter(|f| f.owner.to_string() == party);
        let funding = funding.ok_or_else(not_found)?;
        let amount: Money = request.amount;
        if amount.currency() != funding.currency || amount.minor_units() <= 0 {
            return Err(GeneralError::InvalidRequest { field: "amount" }.into());
        }
        let settings = self.settings();
        let most = settings.topup_card_max.min(settings.topup_day_max);
        if amount.minor_units() > most {
            return Err(refused(CardError::TopupLimit));
        }
        let fee = match self.parts.money.quote_topup(&wallet, amount).await {
            Said::Done(fee) if fee.currency() == funding.currency && fee.minor_units() >= 0 => fee,
            Said::Refused => return Err(refused(CardError::OutsideCardRefused)),
            _ => return Err(refused(CardError::ProcessorUnavailable)),
        };
        let id = uuid(HoldId::new(&*self.parts.clock, &*self.parts.random).to_bytes());
        transaction(&self.boundaries, ctx, "card.PrepareTopUp", move |tx| {
            let (once, id, party) = (once.clone(), id.clone(), party.clone());
            let wallet = wallet.clone();
            Box::pin(async move {
                if let Some(first) = once.answered(tx).await? {
                    return Ok(first);
                }
                let currency = amount.currency();
                let row = (&*id, &*party, &*wallet, currency.code());
                tx.run::<InsertTopUp>((
                    row.0,
                    row.1,
                    row.2,
                    row.3,
                    amount.minor_units(),
                    fee.minor_units(),
                ))
                .await?;
                let money = |m: Money| {
                    json!({ "currencyCode": currency.code(),
                        "minorUnits": m.minor_units().to_string() })
                };
                let answer = json!({ "topupId": id, "amount": money(amount), "fee": money(fee) });
                once.answer(tx, message(answer)?).await
            })
        })
        .await
    }

    /// The component of the processor has read the card of a top-up and asks whether it may
    /// take the money. Only `Ok` allows it, and only once.
    ///
    /// # Errors
    /// `OutsideCardRefused` for a card of somebody else, `TopupLimit`, and
    /// `ProcessorUnavailable` where nothing can be said.
    pub async fn top_up_card(
        &self,
        ctx: &mut Context,
        id: &str,
        card: &OutsideCard,
    ) -> Result<(), CardError> {
        match self.take_card(ctx, id, card).await {
            Ok(()) => Ok(()),
            Err(Fault::Card(error)) => Err(error),
            Err(_) => Err(CardError::ProcessorUnavailable),
        }
    }

    async fn take_card(
        &self,
        ctx: &mut Context,
        id: &str,
        card: &OutsideCard,
    ) -> Result<(), Fault> {
        let key = id.to_owned();
        let found = transaction(&self.boundaries, ctx, "card.PrepareTopUp", move |tx| {
            let id = key.clone();
            Box::pin(async move { read_topup(tx, &id).await })
        })
        .await?;
        let holder = PartyId::parse(&found.holder).map_err(|_| Fault::Damaged("holder"))?;
        let person = self.parts.parties.person(holder).await;
        let name = plain(&card.holder_name);
        let own = person.is_some_and(|p| {
            plain(&p.name) == name || p.latin_name.is_some_and(|latin| plain(&latin) == name)
        });
        if !own {
            return Err(refused(CardError::OutsideCardRefused));
        }
        let now = self.now_ms();
        let day = self.day_start(now)?;
        let (module, id, reference) = (self.clone(), id.to_owned(), card.reference.clone());
        transaction(&self.boundaries, ctx, "card.PrepareTopUp", move |tx| {
            let (module, id, reference) = (module.clone(), id.clone(), reference.clone());
            Box::pin(async move {
                let t = read_topup(tx, &id).await?;
                tx.optional::<LockHolder>((&t.holder,)).await?;
                if read_topup(tx, &id).await?.state != "prepared" {
                    return Err(refused(CardError::OutsideCardRefused));
                }
                let settings = module.settings();
                let sums = tx
                    .optional::<TopUpSums>((&t.holder, &reference, day))
                    .await?;
                let (today, of_card, ever, first) = sums.ok_or(Fault::Damaged("sums"))?;
                let waiting = i64::try_from(settings.new_card_waiting.as_millis());
                let waiting = waiting.unwrap_or(i64::MAX);
                let new = first.is_none_or(|at| now.saturating_sub(at) < waiting);
                if today.saturating_add(t.amount) > settings.topup_day_max
                    || of_card.saturating_add(t.amount) > settings.topup_card_max
                    || (new && waiting > 0 && ever.saturating_add(t.amount) > settings.new_card_max)
                {
                    return Err(refused(CardError::TopupLimit));
                }
                tx.run::<SaveTopUp>((&id, "taking", Some(&*reference), Some(now)))
                    .await?;
                Ok(())
            })
        })
        .await
    }

    /// Credits every top-up whose payment an enquiry confirms; a lost callback changes nothing
    /// (`CRD-075`). To be called also when the component reports an end.
    pub(crate) async fn settle_topups(&self, ctx: &mut Context) -> Result<(), Fault> {
        let found = transaction(&self.boundaries, ctx, "card.Sweep", |tx| {
            Box::pin(async move { Ok(tx.all::<OpenTopUps>(()).await?) })
        })
        .await?;
        for (id,) in found {
            let state = match self.parts.money.enquire_topup(&id).await {
                Said::Done(paid) => {
                    let key = id.clone();
                    let t = transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
                        let id = key.clone();
                        Box::pin(async move { read_topup(tx, &id).await })
                    })
                    .await?;
                    let amount = amount_of(&t.currency, t.amount)?;
                    let fee = amount_of(&t.currency, t.fee)?;
                    let money = &self.parts.money;
                    if !paid {
                        "failed"
                    } else if money.credit_topup(&id, &t.wallet, amount, fee).await {
                        "credited"
                    } else {
                        continue;
                    }
                }
                Said::Refused | Said::Unconfirmed => continue,
            };
            transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
                let id = id.clone();
                Box::pin(async move {
                    if read_topup(tx, &id).await?.state == "taking" {
                        tx.run::<SaveTopUp>((&id, state, None, None)).await?;
                    }
                    Ok(())
                })
            })
            .await?;
        }
        Ok(())
    }
}

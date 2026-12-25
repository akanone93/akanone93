// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Points (`MKT-080` to `MKT-085`). The balance is the sum of its lots in the database; a
//! redemption holds its points there before `movement` is asked.

use kit_contract::{Admitted, Refused, Token};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{CalendarDate, MovementId, OfferId, PartyId};
use kit_money::Money;

use crate::module::{read_answer, session_party};
use crate::queries::{
    ExpirePoints, FinishRedemption, NoticeExpiring, PointsOf, PointsTotals, RedeemPointsOf,
    RedemptionAnswered,
};
use crate::rewards::{currency_of, movement_of, party_of};
use crate::{
    Fault, GetPointsRequest, GetPointsResponse, MarketError, MarketEvent, MarketModule,
    MarketPointsExpiring, MarketPointsRedeemed, MarketRedeemTarget, PointRate, RedeemPointsRequest,
    RedeemPointsResponse, RewardAsk, RewardKind, Sent, op,
};

/// Lots of one run of the job.
const BATCH: usize = 100;

/// What the points pay for, with what the database must know about it.
struct Paid {
    target: MarketRedeemTarget,
    fee_movement: Option<String>,
    fee: Option<i64>,
    offer: Option<(OfferId, String)>,
    code: Option<(Token, String)>,
}

/// What the database holds for a redemption.
struct Held {
    movement: MovementId,
    value: Money,
    done: bool,
}

fn held(row: (String, Option<String>, Option<i64>, Option<String>)) -> Result<Held, Fault> {
    match row {
        (outcome, Some(movement), Some(value), Some(currency))
            if matches!(&*outcome, "NEW" | "ASKED" | "DONE") =>
        {
            Ok(Held {
                movement: movement_of(&movement)?,
                value: Money::new(currency_of(&currency)?, value),
                done: outcome == "DONE",
            })
        }
        (outcome, ..) if outcome == "KEY_REUSED" => Err(Fault::General(GeneralError::KeyReused)),
        (outcome, ..) if outcome == "OFFER" => Err(MarketError::OfferNotAvailable.into()),
        (outcome, ..) if outcome == "FEE" => Err(Fault::invalid("fee_movement_id")),
        _ => Err(MarketError::PointsNotEnough.into()),
    }
}

/// The money of these points at this rate, rounded down.
fn worth(rate: PointRate, points: i64) -> Option<Money> {
    let product = i128::from(points).checked_mul(i128::from(rate.money.minor_units()))?;
    let minor = product.checked_div(i128::from(rate.points))?;
    let minor = i64::try_from(minor).ok()?;
    (rate.points > 0 && minor >= 0).then(|| Money::new(rate.money.currency(), minor))
}

impl MarketModule {
    pub(crate) async fn points(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetPoints>,
        request: &GetPointsRequest,
    ) -> Result<GetPointsResponse, Fault> {
        let party = session_party(admitted)?.to_string();
        let before = request
            .page_token
            .as_ref()
            .map(|t| t.as_str().parse::<i64>())
            .transpose()
            .map_err(|_| Fault::invalid("page_token"))?;
        let row = ctx
            .read_boxed(|rx| {
                let party = &party;
                Box::pin(async move { rx.optional::<PointsOf>((party, before)).await })
            })
            .await?;
        read_answer(&row.ok_or(Fault::Damaged("points"))?.0)
    }

    async fn rate(&self) -> Result<PointRate, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.RedeemPoints",
            "rate",
            Moment::BeforeSending,
        ));
        self.outside.point_rate().await?.ok_or(Fault::unavailable())
    }

    /// The target of a request and what is known about it. A field that does not belong to
    /// the target, and a target that is not known, are refused.
    async fn paid_for(
        &self,
        person: PartyId,
        request: &RedeemPointsRequest,
        id: MovementId,
    ) -> Result<Paid, Fault> {
        let target = request.target.unwrap_or(MarketRedeemTarget::Wallet);
        let mut paid = Paid {
            target,
            fee_movement: None,
            fee: None,
            offer: None,
            code: None,
        };
        match (target, request.fee_movement_id, request.offer_id) {
            (MarketRedeemTarget::Wallet, None, None) => {}
            (MarketRedeemTarget::Fee, Some(movement), None) => {
                self.boundaries.step_boundary(Boundary::new(
                    "market.RedeemPoints",
                    "fee",
                    Moment::BeforeSending,
                ));
                let fee = self.outside.fee_of(movement, person).await?;
                let fee = fee.ok_or(Fault::not_found())?;
                let rate = self.rate().await?;
                paid.fee = (fee.currency() == rate.money.currency()).then(|| fee.minor_units());
                paid.fee_movement = Some(movement.to_string());
            }
            (MarketRedeemTarget::Coupon, None, Some(offer)) => {
                let text = offer.to_string();
                // The code follows the movement that was held first, so a repeat finds it.
                let code = self.single_code("market.RedeemPoints", &text, id).await?;
                paid.offer = Some((offer, text));
                paid.code = Some(code);
            }
            _ => return Err(Fault::invalid("target")),
        }
        Ok(paid)
    }

    pub(crate) async fn redeem(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RedeemPoints>,
        request: &RedeemPointsRequest,
        id: MovementId,
    ) -> Result<RedeemPointsResponse, Fault> {
        let person = session_party(admitted)?;
        if request.points <= 0 {
            return Err(Fault::invalid("points"));
        }
        let paid = self.paid_for(person, request, id).await?;
        let held = self
            .hold(ctx, admitted, (person, request.points), (&paid, id))
            .await?;
        let answer = RedeemPointsResponse {
            value: held.value,
            movement_id: held.movement,
        };
        let coupon = paid.target == MarketRedeemTarget::Coupon;
        if !held.done {
            let points = Money::new(self.settings.points_currency, request.points);
            let ask = RewardAsk {
                movement: held.movement,
                kind: RewardKind::PointsRedeem,
                party: person,
                shop: None,
                money: (!coupon).then_some(held.value),
                points: Some(points),
            };
            self.boundaries.step_boundary(Boundary::new(
                "market.RedeemPoints",
                "redeem",
                Moment::BeforeSending,
            ));
            if let Sent::Refused(refused) = self.outside.reward(&ask).await? {
                return Err(self.give_back(ctx, held.movement, refused).await?);
            }
        }
        if let Some((offer, text)) = &paid.offer {
            // A repeat has a new ID: the code is made again from the held movement.
            let (code, _) = self
                .single_code("market.RedeemPoints", text, held.movement)
                .await?;
            self.boundaries.step_boundary(Boundary::new(
                "market.RedeemPoints",
                "hand_code",
                Moment::BeforeSending,
            ));
            self.outside.hand_code(person, *offer, &code).await?;
        }
        if !held.done {
            self.answered(ctx, "market.RedeemPoints", held.movement)
                .await?;
        }
        Ok(answer)
    }

    /// Keeps that nothing is left to ask for this redemption.
    pub(crate) async fn answered(
        &self,
        ctx: &mut Context,
        operation: &'static str,
        movement: MovementId,
    ) -> Result<(), Fault> {
        let movement = movement.to_string();
        self.boundaries
            .step_boundary(Boundary::new(operation, "answered", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(operation), |tx| {
            let movement = &movement;
            Box::pin(async move {
                tx.optional::<RedemptionAnswered>((movement,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn hold(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RedeemPoints>,
        (person, points): (PartyId, i64),
        (paid, id): (&Paid, MovementId),
    ) -> Result<Held, Fault> {
        let scope = admitted.scope().ok_or(Fault::invalid("idempotency_key"))?;
        let rate = self.rate().await?;
        let value = worth(rate, points).ok_or(Fault::invalid("points"))?;
        let movement = id.to_string();
        let party = person.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "market.RedeemPoints",
            "hold",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("market.RedeemPoints"), |tx| {
            let (scope, movement, party) = (&scope, &movement, &party);
            Box::pin(async move {
                let params = (
                    &**movement,
                    &**party,
                    &*scope.principal,
                    &*scope.key,
                    points,
                    i64::from(self.settings.min_redeem),
                    self.settings.points_currency.code(),
                    value.minor_units(),
                    value.currency().code(),
                    paid.target.code(),
                    paid.fee_movement.as_deref(),
                    paid.fee,
                    paid.offer.as_ref().map(|(_, text)| text.as_str()),
                    paid.code.as_ref().map(|(_, hash)| hash.as_str()),
                );
                let row = tx.optional::<RedeemPointsOf>(params).await?;
                held(row.ok_or(Fault::Damaged("redemption"))?)
            })
        })
        .await
    }

    /// The engine refused: the points are back, and its refusal is passed on.
    async fn give_back(
        &self,
        ctx: &mut Context,
        movement: MovementId,
        refused: Box<Refused>,
    ) -> Result<Fault, Fault> {
        let movement = movement.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "market.RedeemPoints",
            "restore",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("market.RedeemPoints"), |tx| {
            let movement = &movement;
            Box::pin(async move { self.finish_redemption(tx, movement, false).await })
        })
        .await?;
        Ok(Fault::Passed(refused))
    }

    /// The known end of a redemption.
    pub(crate) async fn finish_redemption(
        &self,
        tx: &mut Tx<'_>,
        movement: &str,
        done: bool,
    ) -> Result<(), Fault> {
        let take = MovementId::new(&*self.clock, &*self.random).to_string();
        let row = tx
            .optional::<FinishRedemption>((movement, done, &take))
            .await?;
        if let (true, Some((party, points))) = (done, row) {
            let event = MarketEvent::PointsRedeemed(MarketPointsRedeemed {
                party_id: party_of(&party)?,
                points,
            });
            kit_events::write(tx, &party, &event).await?;
        }
        Ok(())
    }

    /// Ends the lots past their lifetime and gives notice of those that end soon (`MKT-081`).
    /// Returns how many lots ended.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn expire_points(&self, ctx: &mut Context) -> Result<usize, Fault> {
        let ids: Vec<String> = (0..BATCH)
            .map(|_| MovementId::new(&*self.clock, &*self.random).to_string())
            .collect();
        self.boundaries.step_boundary(Boundary::new(
            "market.expirePoints",
            "expire",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("market.expirePoints"), |tx| {
            let ids = &ids;
            Box::pin(async move {
                let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
                let expired = tx.optional::<ExpirePoints>((&*ids,)).await?;
                let days = i64::from(self.settings.expiry_notice_days);
                let limit = i64::try_from(BATCH).map_err(|_| Fault::Damaged("batch"))?;
                for (party, points, day) in tx.all::<NoticeExpiring>((days, limit)).await? {
                    if points == 0 {
                        continue;
                    }
                    let event = MarketEvent::PointsExpiring(MarketPointsExpiring {
                        party_id: party_of(&party)?,
                        points,
                        date: CalendarDate::parse(&day).map_err(|_| Fault::Damaged("day"))?,
                    });
                    kit_events::write(tx, &party, &event).await?;
                }
                let expired = expired.ok_or(Fault::Damaged("expiry"))?.0;
                usize::try_from(expired).map_err(|_| Fault::Damaged("expiry"))
            })
        })
        .await
    }

    /// Reports the value of open and pending points at the redemption rate, once a day
    /// (`MKT-085`).
    ///
    /// # Errors
    /// Those of the database, and when the rate or `reporting` does not answer.
    pub async fn report_points_value(&self, ctx: &mut Context) -> Result<(), Fault> {
        let row = ctx
            .read_boxed(|rx| Box::pin(async move { rx.optional::<PointsTotals>(()).await }))
            .await?;
        let (open, pending) = row.ok_or(Fault::Damaged("points"))?;
        let rate = self.rate().await?;
        let open = worth(rate, open).ok_or(Fault::Damaged("rate"))?;
        let pending = worth(rate, pending).ok_or(Fault::Damaged("rate"))?;
        self.boundaries.step_boundary(Boundary::new(
            "market.reportPoints",
            "report",
            Moment::BeforeSending,
        ));
        self.outside
            .report_points(self.clock.now(), open, pending)
            .await?;
        Ok(())
    }
}

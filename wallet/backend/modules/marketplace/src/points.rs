// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Points (`MKT-080` to `MKT-085`). The balance is the sum of its lots in the database; a
//! redemption holds its points there before `movement` is asked.

use kit_contract::{Admitted, Refused};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{CalendarDate, MovementId, PartyId};
use kit_money::Money;

use crate::module::{read_answer, session_party};
use crate::queries::{
    ExpirePoints, FinishRedemption, NoticeExpiring, PointsOf, PointsTotals, RedeemPointsOf,
};
use crate::rewards::{currency_of, movement_of, party_of};
use crate::{
    Fault, GetPointsRequest, GetPointsResponse, MarketError, MarketEvent, MarketModule,
    MarketPointsExpiring, MarketPointsRedeemed, PointRate, RedeemPointsRequest,
    RedeemPointsResponse, RewardAsk, RewardKind, Sent, op,
};

/// Lots of one run of the job.
const BATCH: usize = 100;

/// What the database holds for a redemption.
struct Held {
    movement: MovementId,
    value: Money,
    done: bool,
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
        let held = self
            .hold(ctx, admitted, (person, request.points), id)
            .await?;
        let answer = RedeemPointsResponse {
            value: held.value,
            movement_id: held.movement,
        };
        if held.done {
            return Ok(answer);
        }
        let points = Money::new(self.settings.points_currency, request.points);
        let ask = RewardAsk {
            movement: held.movement,
            kind: RewardKind::PointsRedeem,
            party: person,
            shop: None,
            money: Some(held.value),
            points: Some(points),
        };
        self.boundaries.step_boundary(Boundary::new(
            "market.RedeemPoints",
            "redeem",
            Moment::BeforeSending,
        ));
        match self.outside.reward(&ask).await? {
            Sent::Accepted => Ok(answer),
            Sent::Refused(refused) => Err(self.give_back(ctx, held.movement, refused).await?),
        }
    }

    async fn hold(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RedeemPoints>,
        (person, points): (PartyId, i64),
        id: MovementId,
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
                );
                let row = tx.optional::<RedeemPointsOf>(params).await?;
                match row.ok_or(Fault::Damaged("redemption"))? {
                    (outcome, Some(movement), Some(value), Some(currency))
                        if matches!(&*outcome, "NEW" | "ASKED" | "DONE") =>
                    {
                        Ok(Held {
                            movement: movement_of(&movement)?,
                            value: Money::new(currency_of(&currency)?, value),
                            done: outcome == "DONE",
                        })
                    }
                    (outcome, ..) if outcome == "KEY_REUSED" => {
                        Err(Fault::General(GeneralError::KeyReused))
                    }
                    _ => Err(MarketError::PointsNotEnough.into()),
                }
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

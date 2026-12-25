// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The money of a dispute, moved only by its owner (SUP-065, 068, 091). This module books
//! nothing: it asks, under the key of dispute, act and round, until the owner has answered.

use kit_contract::Refusal;
use kit_db::{Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::{DisputeId, MovementId, StaffId};
use kit_money::Money;

use crate::complaint::changed;
use crate::dispute_row::{DisputeRow, dispute_row};
use crate::dispute_sweep::work;
use crate::fault::Fault;
use crate::queries::{
    AskMoney, ConfirmMoney, MoneyDone, MoneyOf, MoneyOpen, MoneyOpenRow, MoneyRefused, MoneyTold,
    TakeBack,
};
use crate::{
    Act, Compensation, DisputeNotice, Ports, Remedy, RemedyAnswer, SupportError, SupportModule,
    SweepFailed,
};

fn movement_of(row: RowId) -> Result<MovementId, Fault> {
    MovementId::from_bytes(*row.as_bytes()).map_err(|_| Fault::Damaged("movement"))
}

impl<P: Ports> SupportModule<P> {
    /// Books the provisional credit of a dispute through the owner of the money, who has a
    /// second person approve it, or asks again what became of it (SUP-065).
    ///
    /// # Errors
    /// General refusals for a person who is concerned, another amount than asked before, an
    /// amount that `support.provisionalCredit` does not allow and a dispute that was decided.
    pub(crate) async fn provisional_credit(
        &self,
        ctx: &mut Context,
        dispute: DisputeId,
        staff: StaffId,
        amount: Money,
    ) -> Result<Compensation, Refusal<SupportError>> {
        let id = dispute_row(dispute);
        let by = staff.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "support.dispute_money",
            "provisional_credit 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(work(), |tx| {
            let by = &by;
            Box::pin(async move {
                let row = self.locked_dispute(tx, id).await?;
                for party in [Some(row.party()?), row.other_party()?]
                    .into_iter()
                    .flatten()
                {
                    self.not_conflicted(staff, RowId::new(party.to_bytes()))
                        .await?;
                }
                let most = row.int("provisional_max").unwrap_or(0);
                let minor = amount.minor_units();
                if amount.currency().code() != row.word("currency")?
                    || minor <= 0
                    || minor > most.min(row.number_at("amount")?)
                {
                    return Err(Fault::invalid("amount"));
                }
                let money = tx.all::<MoneyOf>((id,)).await?;
                let asked = money.iter().find(|m| m.0 == "provisional_credit");
                match asked {
                    Some(m) if m.2 != minor => Err(changed()),
                    Some(_) => Ok(()),
                    None if ["decided", "closed"].contains(&row.state()?) => Err(changed()),
                    None => {
                        let ask = (id, "provisional_credit", 0, minor, Some(&**by));
                        tx.run::<AskMoney>(ask).await?;
                        Ok(())
                    }
                }
            })
        })
        .await?;
        self.move_money(ctx).await?;
        let money = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<MoneyOf>((id,)).await?) })
            })
            .await?;
        let found = money.iter().find(|m| m.0 == "provisional_credit");
        let (_, state, _, _, movement) = found.ok_or(Fault::Damaged("money"))?;
        Ok(match (state.as_str(), movement) {
            ("done", Some(movement)) => Compensation::Paid(movement_of(*movement)?),
            ("refused", _) => Compensation::Refused,
            _ => Compensation::Waiting,
        })
    }

    /// The program tells that a movement is completed or linked (`movement.completed`,
    /// `movement.linked`). One that no dispute knows changes nothing.
    ///
    /// # Errors
    /// Of the database.
    pub async fn movement_completed(
        &self,
        ctx: &mut Context,
        movement: MovementId,
    ) -> Result<(), SweepFailed> {
        let row = RowId::new(movement.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "support.dispute_money",
            "movement_completed 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(work(), |tx| {
            Box::pin(async move {
                tx.run::<ConfirmMoney>((row,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(())
    }

    /// Takes back what was credited once there is a result, and asks the owners for all
    /// that is open.
    pub(crate) async fn move_money(&self, ctx: &mut Context) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "support.dispute_money",
            "move_money 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(work(), |tx| {
            Box::pin(async move {
                tx.run::<TakeBack>(()).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<MoneyOpen>(()).await?) })
            })
            .await?;
        let ids = rows.iter().map(|row| DisputeRow::read(&row.6)?.row());
        let ids = ids.collect::<Result<Vec<_>, Fault>>()?;
        self.mark_tried(ctx, &[], &[], &ids).await?;
        for row in rows {
            self.move_one(ctx, &row).await?;
        }
        Ok(())
    }

    async fn move_one(&self, ctx: &mut Context, row: &MoneyOpenRow) -> Result<(), Fault> {
        let (act, round, amount, asked_by, credit, told, document) = row;
        let dispute = DisputeRow::read(document)?;
        let act = Act::of(act).ok_or(Fault::Damaged("act"))?;
        let (id, round) = (dispute.row()?, *round);
        let back = matches!(
            act,
            Act::TakeBackProvisional | Act::TakeBackCredit | Act::TakeBackResult
        );
        // A credit is taken back only after the customer was told (SUP-065).
        if back && !told {
            let notice = DisputeNotice {
                dispute: dispute.id()?,
                party: dispute.party()?,
                code: kit_contract::Code::parse(if act == Act::TakeBackResult {
                    "result_taken_back"
                } else {
                    "credit_taken_back"
                })
                .map_err(|_| Fault::Damaged("code"))?,
                number: dispute.word("number")?.to_owned(),
                due_at: dispute.moment("due_ms")?,
                authority: None,
            };
            self.boundaries.step_boundary(Boundary::new(
                "support.dispute_money",
                "move_one 1",
                Moment::BeforeSending,
            ));
            if self.ports.tell_party(notice).await.is_none() {
                return Ok(());
            }
            self.boundaries.step_boundary(Boundary::new(
                "support.dispute_money",
                "move_one 2",
                Moment::BeforeStoring,
            ));
            ctx.transaction_boxed(work(), |tx| {
                Box::pin(async move {
                    tx.run::<MoneyTold>((id, act.code(), round)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        let movement = match credit {
            Some(credit) => movement_of(*credit)?,
            None => dispute.movement()?,
        };
        let asked_by = asked_by
            .as_deref()
            .map(StaffId::parse)
            .transpose()
            .map_err(|_| Fault::Damaged("staff"))?;
        let remedy = Remedy {
            dispute: dispute.id()?,
            act,
            round: u32::try_from(round).map_err(|_| Fault::Damaged("round"))?,
            movement,
            party: dispute.party()?,
            amount: dispute.money(*amount)?,
            asked_by,
        };
        self.boundaries.step_boundary(Boundary::new(
            "support.dispute_money",
            "move_one 3",
            Moment::BeforeSending,
        ));
        let answer = self.ports.carry_out(remedy).await;
        self.keep_money_answer(ctx, id, round, &remedy, answer)
            .await
    }

    async fn keep_money_answer(
        &self,
        ctx: &mut Context,
        id: RowId,
        round: i32,
        remedy: &Remedy,
        answer: Option<RemedyAnswer>,
    ) -> Result<(), Fault> {
        let act = remedy.act;
        match answer {
            None | Some(RemedyAnswer::Waiting) => Ok(()),
            Some(RemedyAnswer::Refused) => {
                self.boundaries.step_boundary(Boundary::new(
                    "support.dispute_money",
                    "keep_money_answer 1",
                    Moment::BeforeChange,
                ));
                ctx.transaction_boxed(work(), |tx| {
                    Box::pin(async move {
                        tx.run::<MoneyRefused>((id, act.code(), round)).await?;
                        Ok::<_, Fault>(())
                    })
                })
                .await
            }
            Some(RemedyAnswer::Done {
                movement,
                completed,
                approved_by,
            }) => {
                // Without a second person the provisional credit is not known to be booked.
                let second = approved_by.filter(|s| Some(*s) != remedy.asked_by);
                if act == Act::ProvisionalCredit && second.is_none() {
                    return Ok(());
                }
                let row = RowId::new(movement.to_bytes());
                let by = second.map(|s| s.to_string());
                self.boundaries.step_boundary(Boundary::new(
                    "support.dispute_money",
                    "keep_money_answer 2",
                    Moment::BeforeChange,
                ));
                ctx.transaction_boxed(work(), |tx| {
                    let by = by.as_deref();
                    Box::pin(async move {
                        let params = (id, act.code(), round, row, by, completed);
                        tx.run::<MoneyDone>(params).await?;
                        Ok::<_, Fault>(())
                    })
                })
                .await
            }
        }
    }
}

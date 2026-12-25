// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Compensation (SUP-048): asked from the owner of the money, never booked here. No operation
//! of the module reaches it; the program calls it.

use kit_contract::Refusal;
use kit_db::{Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ComplaintId, MovementId, PartyId, StaffId};
use kit_money::Money;

use crate::case_view::{case_row, party_of};
use crate::complaint::changed;
use crate::fault::Fault;
use crate::queries::{ApproveCompensation, AskCompensation, LinkCompensation, RefuseCompensation};
use crate::{Ports, SupportError, SupportModule};

/// An adjustment that the owner of the money is asked for.
#[derive(Clone, Copy, Debug)]
pub struct Adjustment {
    /// The complaint; also the key under which a repeat pays nothing again.
    pub complaint: ComplaintId,
    /// To whom.
    pub party: PartyId,
    /// How much.
    pub amount: Money,
    /// Who asked for it first; somebody else approves.
    pub asked_by: StaffId,
}

/// What the owner of the money says of an adjustment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdjustmentAnswer {
    /// Not yet decided.
    Waiting,
    /// Refused; nothing was booked.
    Refused,
    /// Approved and booked.
    Approved {
        /// The movement.
        movement: MovementId,
        /// The second person.
        approved_by: StaffId,
    },
}

/// Where the compensation of a complaint stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compensation {
    /// Asked; neither paid nor refused.
    Waiting,
    /// Refused.
    Refused,
    /// Paid by this movement.
    Paid(MovementId),
}

/// What the database holds after the asking.
enum Asked {
    Open(Adjustment),
    Ended(Compensation),
}

fn cause() -> Cause {
    Cause::operation("support.Compensate")
}

fn movement(row: RowId) -> Result<MovementId, Fault> {
    MovementId::from_bytes(*row.as_bytes()).map_err(|_| Fault::Damaged("movement"))
}

impl<P: Ports> SupportModule<P> {
    /// Asks for the compensation of a complaint, or asks again what became of it.
    ///
    /// # Errors
    /// `HandlerExcluded` for who is complained about; general refusals for an amount above
    /// `support.compensationMax`, another amount than asked before, a complaint that was not
    /// upheld, or an approval by the person who asked.
    pub(crate) async fn compensate(
        &self,
        ctx: &mut Context,
        complaint: ComplaintId,
        staff: StaffId,
        amount: Money,
    ) -> Result<Compensation, Refusal<SupportError>> {
        let settings = self.settings().await?;
        let limit = settings.compensation_max;
        let limit = limit.filter(|m| m.currency() == amount.currency());
        let limit = limit.map_or(0, Money::minor_units);
        if amount.minor_units() <= 0 || limit <= 0 {
            return Err(Fault::invalid("amount").into());
        }
        match self.ask_owner(ctx, complaint, staff, amount, limit).await? {
            Asked::Ended(end) => Ok(end),
            Asked::Open(adjustment) => Ok(self.follow(ctx, adjustment).await?),
        }
    }

    async fn ask_owner(
        &self,
        ctx: &mut Context,
        complaint: ComplaintId,
        staff: StaffId,
        amount: Money,
        limit: i64,
    ) -> Result<Asked, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "support.compensation",
            "ask_owner 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause(), |tx| {
            Box::pin(async move {
                let row = self.locked_case(tx, complaint).await?;
                if self.excluded(staff, &row).await? {
                    return Err(self.refused_handler(staff, row.id).await);
                }
                self.not_conflicted(staff, row.party).await?;
                let currency = amount.currency().code();
                let by = staff.to_string();
                let params = (row.id, amount.minor_units(), currency, &*by, limit);
                let answer = tx.optional::<AskCompensation>(params).await?;
                let (word, first, paid) = answer.ok_or(Fault::Damaged("answer"))?;
                match word.as_str() {
                    "asked" => {}
                    "approved" => {
                        let paid = paid.ok_or(Fault::Damaged("movement"))?;
                        return Ok(Asked::Ended(Compensation::Paid(movement(paid)?)));
                    }
                    "refused" => return Ok(Asked::Ended(Compensation::Refused)),
                    "over" => return Err(Fault::invalid("amount")),
                    _ => return Err(changed()),
                }
                let first = first.ok_or(Fault::Damaged("person"))?;
                let asked_by = StaffId::parse(&first).map_err(|_| Fault::Damaged("person"))?;
                Ok::<_, Fault>(Asked::Open(Adjustment {
                    complaint,
                    party: party_of(row.party)?,
                    amount,
                    asked_by,
                }))
            })
        })
        .await
    }

    /// Asks the owner of the money outside any transaction and keeps what it says. No answer
    /// leaves it open.
    async fn follow(
        &self,
        ctx: &mut Context,
        adjustment: Adjustment,
    ) -> Result<Compensation, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "support.compensation",
            "follow 1",
            Moment::BeforeSending,
        ));
        let answer = self.ports.adjustment(adjustment).await;
        let row = case_row(adjustment.complaint);
        match answer {
            None | Some(AdjustmentAnswer::Waiting) => Ok(Compensation::Waiting),
            Some(AdjustmentAnswer::Refused) => {
                self.boundaries.step_boundary(Boundary::new(
                    "support.compensation",
                    "follow 2",
                    Moment::BeforeStoring,
                ));
                ctx.transaction_boxed(cause(), |tx| {
                    Box::pin(async move {
                        tx.run::<RefuseCompensation>((row,)).await?;
                        Ok::<_, Fault>(Compensation::Refused)
                    })
                })
                .await
            }
            Some(AdjustmentAnswer::Approved {
                movement,
                approved_by,
            }) => {
                if approved_by == adjustment.asked_by {
                    return Err(Fault::General(GeneralError::NotAllowed));
                }
                let paid = RowId::new(movement.to_bytes());
                self.boundaries.step_boundary(Boundary::new(
                    "support.compensation",
                    "follow 3",
                    Moment::BeforeStoring,
                ));
                ctx.transaction_boxed(cause(), |tx| {
                    Box::pin(async move {
                        let by = approved_by.to_string();
                        if tx.run::<ApproveCompensation>((row, &by, paid)).await? == 1 {
                            tx.run::<LinkCompensation>((row, paid)).await?;
                        }
                        Ok::<_, Fault>(Compensation::Paid(movement))
                    })
                })
                .await
            }
        }
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the transaction of a cut-off stores: lines, sums, movements, hold and decision.

use kit_db::Tx;
use serde_json::{Value, json};

use crate::calc::{self, Sums, add, sub};
use crate::close::{Closing, Party, figures, insert_lines};
use crate::fault::{Fault, down};
use crate::module::SettlementModule;
use crate::ports::{Booking, Outside};
use crate::queries::{CloseBatch, KnownMovements, PendingPayouts, TakeCarried};
use crate::reserve::{Reserve, keep_reserve, reserve};
use crate::{SettlementBatchKind, SettlementLineKind};

/// What of the figures is booked and stored; nothing for a batch that differs.
struct Booked {
    agrees: bool,
    release: i64,
    keep: i64,
    debt: i64,
    payout: i64,
    charge: i64,
    carried: i64,
    carried_out: i64,
    float_kept: i64,
    movements: Vec<String>,
}

fn row(closing: &Closing<'_>, sums: &Sums, warnings: &[&str], booked: &Booked) -> Value {
    let Closing {
        open,
        seen,
        money,
        instant,
        ..
    } = *closing;
    let last = seen.statement.lines.last();
    json!({"kind": closing.kind.code(),
        "seq_to": last.map_or(open.seq_from.saturating_sub(1), |l| l.seq),
        "business_date": seen.terms.business_date, "gross": sums.gross, "fees": sums.fees,
        "taxes": sums.taxes, "refunds": sums.refunds, "chargebacks": sums.chargebacks,
        "corrections": sums.corrections, "carried_in": booked.carried,
        "reserve_released": booked.release, "debt_recovered": booked.debt,
        "reserve_kept": booked.keep, "charge": booked.charge, "payout": booked.payout,
        "carried_out": booked.carried_out, "float_kept": booked.float_kept,
        "line_count": seen.statement.lines.len(),
        "lines_hash": calc::hash(&seen.statement.lines, money), "warnings": warnings,
        "money_step": seen.terms.money_step, "differs": !booked.agrees,
        "movements": booked.movements,
        "prepared_by": instant.and_then(|i| i.prepared_by.clone()),
        "pay_to": instant.map(|i| i.pay_to),
        "destination_id": instant.and_then(|i| i.destination_id.clone()),
        "delay_bound": seen.bound.map(kit_ids::Instant::unix_millis)})
}

impl<O: Outside> SettlementModule<O> {
    /// The figures of the open batch, and their movements and hold in this transaction.
    async fn booked(
        &self,
        tx: &mut Tx<'_>,
        closing: &Closing<'_>,
        party: &Party,
        sums: &Sums,
        agrees: bool,
    ) -> Result<(Booked, Reserve), Fault> {
        let Closing {
            open,
            seen,
            counterparty,
            money,
            instant,
            ..
        } = *closing;
        let reserve = reserve(tx, counterparty, money, seen).await?;
        let id = open.id.as_str();
        let taken = tx
            .optional::<TakeCarried>((id, counterparty, money))
            .await?;
        let carried = taken.map_or(0, |r| r.0);
        let figures = figures(open, seen, sums, carried, &reserve, money)?;
        let closes = closing.kind == SettlementBatchKind::Closing;
        // At the end of a contract no minimum holds anything back and no float stays.
        let ceiling = open.version.9.filter(|_| !closes);
        let (float_kept, above) = calc::float(figures.available, ceiling)?;
        let asked = match instant {
            Some(_) => {
                let charge = self.outside.charge(counterparty, money, above).await;
                charge.ok_or_else(down)?
            }
            None => 0,
        };
        let minimum = if closes { 0 } else { open.version.2 };
        let free = sub(figures.available, float_kept)?;
        let (payout, charge, carried_out) = calc::result(free, asked, minimum)?;
        if let Some(confirmed) = instant {
            self.confirmed(tx, closing, confirmed, (payout, charge, agrees))
                .await?;
        }
        let mut booked = Booked {
            agrees,
            release: 0,
            keep: 0,
            debt: 0,
            payout: 0,
            charge: 0,
            carried,
            carried_out: 0,
            float_kept: 0,
            movements: Vec::new(),
        };
        if agrees {
            (booked.release, booked.keep, booked.debt) =
                (reserve.released, figures.keep, figures.debt);
            (booked.payout, booked.charge, booked.carried_out) = (payout, charge, carried_out);
            booked.float_kept = float_kept;
            let booking = Booking {
                batch_id: id,
                party_id: &party.0,
                currency: money,
                reserve_release: booked.release,
                reserve_keep: booked.keep,
                debt_recovery: booked.debt,
                hold: payout,
            };
            booked.movements = self.outside.book(tx, &booking).await.map_err(|_| down())?;
        }
        Ok((booked, reserve))
    }

    /// Stores the cut-off; `false` if it has to wait.
    pub(crate) async fn store(
        &self,
        tx: &mut Tx<'_>,
        closing: &Closing<'_>,
        party: &Party,
    ) -> Result<bool, Fault> {
        let sums = calc::sums(&closing.seen.statement.lines)?;
        let Some(agrees) = self.agrees(tx, closing, &sums).await? else {
            return Ok(false);
        };
        let (booked, reserve) = self.booked(tx, closing, party, &sums, agrees).await?;
        let id = closing.open.id.as_str();
        let warnings = self.warnings(tx, closing, &sums, booked.payout).await?;
        self.stops.point()?;
        insert_lines(tx, id, &party.1, closing).await?;
        self.stops.point()?;
        let row = row(closing, &sums, &warnings, &booked).to_string();
        if tx.run::<CloseBatch>((id, row.as_str())).await? != 1 {
            return Err(Fault::Damaged("batch"));
        }
        if agrees {
            keep_reserve(tx, closing, &reserve, booked.keep).await?;
        }
        self.stops.point()?;
        self.decide(tx, id, (party.3, closing.seen.terms.exception_due))
            .await?;
        self.stops.point()?;
        Ok(true)
    }
}

impl<O: Outside> SettlementModule<O> {
    /// Whether lines, sums and balance agree (`STL-012`). `None` while a payout under way
    /// may explain a line of the module that is not yet known.
    pub(crate) async fn agrees(
        &self,
        tx: &mut Tx<'_>,
        closing: &Closing<'_>,
        sums: &Sums,
    ) -> Result<Option<bool>, Fault> {
        let statement = &closing.seen.statement;
        let mut total = statement.opening;
        let mut next = closing.open.seq_from;
        let mut gapless = true;
        let mut own = Vec::new();
        for line in &statement.lines {
            total = add(total, line.net)?;
            gapless &= line.seq == next;
            next = add(line.seq, 1)?;
            if line.kind == SettlementLineKind::Own {
                own.push(line.movement_id.as_str());
            }
        }
        let wanted = i64::try_from(own.len()).map_err(|_| Fault::Damaged("lines"))?;
        let own = json!(own).to_string();
        let keys = (closing.counterparty, closing.money, own.as_str());
        let known = tx
            .optional::<KnownMovements>(keys)
            .await?
            .map_or(0, |r| r.0);
        if known < wanted {
            let pair = (closing.counterparty, closing.money);
            if tx
                .optional::<PendingPayouts>(pair)
                .await?
                .is_some_and(|r| r.0 > 0)
            {
                return Ok(None);
            }
        }
        Ok(Some(
            gapless && !sums.broken && total == statement.closing && known == wanted,
        ))
    }
}

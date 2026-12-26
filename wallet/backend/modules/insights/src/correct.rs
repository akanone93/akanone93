// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `insight.SetCategory`: a correction for one entry or a whole receiver, and the division of a
//! cash withdrawal (`INS-012` to `INS-014`, `INS-016`). The status of the person is held, so
//! two corrections stand one after the other and the second sees the new version.

use kit_contract::Admitted;
use kit_db::Tx;
use kit_ids::PartyId;

use crate::budget_data::refresh;
use crate::category::{CASH, exists, fits};
use crate::entries::{Row, view};
use crate::module::session_party;
use crate::once::Once;
use crate::queries::{
    AddParts, EntryParts, FindEntry, RemoveParts, SetEntryCategory, SetReceiverEntries,
    SetReceiverRule,
};
use crate::sync::assigned;
use crate::{
    Direction, Fault, InsightError, InsightModule, InsightPart, SetCategoryRequest,
    SetCategoryResponse, op,
};

/// The parts must be spending categories whose amounts give the whole withdrawal.
fn split(row: &Row, parts: &[InsightPart]) -> Result<(Vec<String>, Vec<i64>), Fault> {
    let whole = crate::entries::money(&row.3, row.4)?;
    let wrong = || Fault::from(InsightError::SplitInvalid { amount: whole });
    // Only a completed cash withdrawal is divided.
    if row.7 != "cash" || row.10 != 2 || parts.len() > 20 {
        return Err(wrong());
    }
    let mut sum = 0_i64;
    let mut categories = Vec::new();
    let mut amounts = Vec::new();
    for part in parts {
        let category = part.category.as_str();
        let amount = part.amount.minor_units();
        if part.amount.currency() != whole.currency() || amount <= 0 {
            return Err(wrong());
        }
        if !exists(category) || category.starts_with("income.") {
            return Err(Fault::invalid("parts.category"));
        }
        sum = sum.checked_add(amount).ok_or_else(wrong)?;
        categories.push(category.to_owned());
        amounts.push(amount);
    }
    if sum != row.4 {
        return Err(wrong());
    }
    Ok((categories, amounts))
}

struct Held<'a> {
    party: PartyId,
    id: String,
    number: i64,
    entry: &'a str,
}

async fn divide(
    tx: &mut Tx<'_>,
    held: &Held<'_>,
    row: &Row,
    request: &SetCategoryRequest,
) -> Result<Vec<(String, String)>, Fault> {
    if request.category.is_some() || request.all_of_receiver {
        return Err(Fault::invalid("parts"));
    }
    let (categories, amounts) = split(row, &request.parts)?;
    let (id, entry) = (&*held.id, held.entry);
    tx.run::<RemoveParts>((id, entry)).await?;
    tx.run::<AddParts>((id, entry, held.number, &categories, &amounts))
        .await?;
    Ok(tx.all::<SetEntryCategory>((id, entry, CASH)).await?)
}

async fn choose(
    tx: &mut Tx<'_>,
    held: &Held<'_>,
    row: &Row,
    request: &SetCategoryRequest,
) -> Result<Vec<(String, String)>, Fault> {
    let category = request.category.as_ref().map(kit_contract::Code::as_str);
    let category = category.ok_or(Fault::invalid("category"))?;
    let direction = if row.5 == "in" {
        Direction::In
    } else {
        Direction::Out
    };
    let cash = row.7 == "cash";
    // A withdrawal stays a withdrawal; choosing it again takes its division away.
    if cash != (category == CASH) || !fits(category, direction) {
        return Err(Fault::invalid("category"));
    }
    let (id, entry) = (&*held.id, held.entry);
    if cash {
        if request.all_of_receiver {
            return Err(Fault::invalid("all_of_receiver"));
        }
        tx.run::<RemoveParts>((id, entry)).await?;
    }
    let mut changed = tx.all::<SetEntryCategory>((id, entry, category)).await?;
    if request.all_of_receiver {
        let receiver = row.8.as_deref().ok_or(Fault::invalid("all_of_receiver"))?;
        tx.run::<SetReceiverRule>((id, receiver, category, held.number))
            .await?;
        let others = (id, receiver, category, entry);
        changed.extend(tx.all::<SetReceiverEntries>(others).await?);
    }
    Ok(changed)
}

impl InsightModule {
    pub(crate) async fn correct(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetCategory>,
        request: &SetCategoryRequest,
    ) -> Result<SetCategoryResponse, Fault> {
        let party = session_party(admitted)?;
        let number = self.gate_change("insight.SetCategory", tx, party).await?;
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let held = Held {
            party,
            id: party.to_string(),
            number,
            entry: request.entry_id.as_str(),
        };
        // An entry of somebody else looks like one that does not exist.
        let row = tx.optional::<FindEntry>((&held.id, held.entry)).await?;
        let row = row.ok_or_else(Fault::not_found)?;
        if row.9.to_string() != request.etag.as_str() {
            return Err(Fault::changed());
        }
        let changed = if request.parts.is_empty() {
            choose(tx, &held, &row, request).await?
        } else {
            divide(tx, &held, &row, request).await?
        };
        let count = u32::try_from(changed.len()).map_err(|_| Fault::Damaged("count"))?;
        assigned(tx, held.party, changed).await?;
        let bound = self.settings.sum_rows;
        refresh(tx, held.party, number, self.today()?, bound).await?;
        self.boundaries.step_boundary(kit_flow::Boundary::new(
            "insight.SetCategory",
            "store",
            kit_flow::Moment::BeforeChange,
        ));
        let row = tx.optional::<FindEntry>((&held.id, held.entry)).await?;
        let row = row.ok_or(Fault::Damaged("entry"))?;
        let ids = [row.0.clone()];
        let divided = tx.all::<EntryParts>((&held.id, &ids)).await?;
        let answer = SetCategoryResponse {
            entry: view(&row, &divided)?,
            changed: count,
        };
        once.keep(tx, (&held.id, number), &answer).await?;
        Ok(answer)
    }
}

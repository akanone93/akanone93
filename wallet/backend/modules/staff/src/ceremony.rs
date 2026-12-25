// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signed staff key list of a key ceremony (STF-060, STF-061). The ceremony itself is not
//! code; the program hands the two statements of the custodians to the module, which checks
//! and keeps them. The list names no right, so it lets nobody do anything by itself.

use std::collections::BTreeMap;

use kit_contract::Refusal;
use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::StaffId;
use proofs::{Expected, Keys, StaffKey, StaffKeys, Statement, Word as _};

use crate::fault::{Fault, refusal};
use crate::module::staff_row;
use crate::queries::TakeCeremonyList;
use crate::{Outside, StaffError, StaffGroup, StaffModule};

/// What the program gives to take the list of a key ceremony.
pub struct Ceremony<'a> {
    /// The statement `wallet-staff-keys` with the signature of one custodian.
    pub first: &'a str,
    /// The same payload with the signature of another custodian.
    pub second: &'a str,
    /// Who must have signed for whom, and when this is.
    pub expected: Expected<'a>,
    /// The keys of the custodians, as given at installation.
    pub custodians: &'a Keys,
    /// The group of every person of the list, from the record of the ceremony; the signed form
    /// names none.
    pub groups: &'a [(StaffId, StaffGroup)],
}

/// Each person of the list once, with the group; refused unless every person has two keys and a
/// group.
fn persons(
    keys: &[StaffKey],
    groups: &[(StaffId, StaffGroup)],
) -> Result<(Vec<RowId>, Vec<&'static str>), Fault> {
    let mut held: BTreeMap<String, usize> = BTreeMap::new();
    for key in keys {
        let count = held.entry(key.staff().write()).or_default();
        *count = count.saturating_add(1);
    }
    let (mut rows, mut words) = (Vec::new(), Vec::new());
    for (person, count) in held {
        let person = StaffId::parse(&person).map_err(|_| StaffError::KeyNotAccepted)?;
        if count < 2 {
            return Err(StaffError::TwoKeysNeeded.into());
        }
        let group = groups.iter().find(|(id, _)| *id == person);
        let (_, group) = group.ok_or(StaffError::GroupsSeparated)?;
        rows.push(staff_row(person));
        words.push(group.code());
    }
    Ok((rows, words))
}

impl<O: Outside + 'static> StaffModule<O> {
    /// Takes the next list of a key ceremony and gives its keys. It is taken only with the
    /// signatures of two different custodians over the same payload, as the next number after
    /// the last one, with four persons in two groups who each have two keys, and only while
    /// fewer than two access administrators remain.
    ///
    /// # Errors
    /// `KEY_NOT_ACCEPTED` for the statements, `CHANGE_OVER` for a list that is not the next,
    /// `TWO_KEYS_NEEDED`, `GROUPS_SEPARATED` for the persons, `STAFF_RIGHT_MISSING` while the
    /// administrators remain.
    pub async fn take_ceremony_list(
        &self,
        ctx: &mut Context,
        ceremony: Ceremony<'_>,
    ) -> Result<Vec<StaffKey>, Refusal<StaffError>> {
        self.taken(ctx, ceremony).await.map_err(refusal)
    }

    async fn taken(
        &self,
        ctx: &mut Context,
        ceremony: Ceremony<'_>,
    ) -> Result<Vec<StaffKey>, Fault> {
        let unsound = |_| Fault::from(StaffError::KeyNotAccepted);
        let second = Statement::received(ceremony.second.to_owned());
        let list = Statement::received(ceremony.first.to_owned())
            .verify_both::<StaffKeys>(&second, &ceremony.expected, ceremony.custodians)
            .map_err(unsound)?;
        // The number of the list in the database is the register of its use.
        let usage = list.entry().entered();
        let list = list.use_once(usage).map_err(unsound)?;
        let keys = list.body().keys.clone();
        let (rows, groups) = persons(&keys, ceremony.groups)?;
        let number = i64::try_from(list.body().n).map_err(|_| StaffError::KeyNotAccepted)?;
        let before = list.body().before.map(|hash| hash.as_bytes().to_vec());
        let hash = list.payload_hash();
        let (first, second) = (ceremony.first, ceremony.second);
        self.0.boundaries.step_boundary(Boundary::new(
            "staff.TakeCeremonyList",
            "take 1",
            Moment::BeforeChange,
        ));
        let cause = Cause::operation("staff.TakeCeremonyList");
        ctx.transaction_boxed(cause, |tx| {
            let (before, rows, groups) = (&before, &rows, &groups);
            Box::pin(async move {
                let params = (
                    number,
                    before.as_deref(),
                    hash.as_bytes().as_slice(),
                    first,
                    second,
                    rows.as_slice(),
                    groups.as_slice(),
                );
                let word = tx.optional::<TakeCeremonyList>(params).await?;
                match word.ok_or(Fault::Damaged)?.0.as_str() {
                    "ok" => Ok::<_, Fault>(()),
                    "next" => Err(StaffError::ChangeOver.into()),
                    "few" => Err(StaffError::GroupsSeparated.into()),
                    "administered" => Err(StaffError::StaffRightMissing.into()),
                    _ => Err(Fault::Damaged),
                }
            })
        })
        .await?;
        Ok(keys)
    }
}

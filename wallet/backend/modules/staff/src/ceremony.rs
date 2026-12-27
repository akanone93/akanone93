// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signed staff key list of a key ceremony (STF-060, STF-061). The ceremony itself is not
//! code; the program hands the two statements of the custodians to the module, which checks
//! and keeps them, and enters its persons and their keys. The list names no right and no
//! assignment is made: the database gives these persons the two rights of access
//! administration until two persons have held them by assignments (STF-060).

use std::collections::BTreeMap;

use kit_contract::Refusal;
use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::{CredentialId, StaffId};
use proofs::{Expected, Keys, PersonKey, StaffKey, StaffKeys, Statement, Word as _};

use crate::changes::{key_changed, person_changed};
use crate::fault::{Fault, refusal};
use crate::module::{Core, staff_row};
use crate::persons::place;
use crate::queries::{CeremonyActivate, CeremonyKey, CeremonyPerson, TakeCeremonyList};
use crate::{Outside, StaffError, StaffGroup, StaffModule, StaffPersonState};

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
    /// The model of the security key of every credential of the list, from the record of the
    /// ceremony; the signed form names none, and only a permitted model signs in (STF-001).
    pub models: &'a [(Vec<u8>, String)],
}

/// A person as entered: the row, the group and the three values that the list does not say,
/// sealed empty.
struct Entered {
    person: StaffId,
    group: &'static str,
    sealed: [Vec<u8>; 3],
}

/// A key as entered.
struct EnteredKey {
    person: StaffId,
    id: CredentialId,
    credential: Vec<u8>,
    public: Vec<u8>,
    thumbprint: [u8; 32],
    model: String,
    days: (String, String),
}

impl<O: Outside + 'static> Core<O> {
    fn entered_persons(
        &self,
        rows: &[RowId],
        groups: &[&'static str],
    ) -> Result<Vec<Entered>, Fault> {
        let empty = |row, column| self.secrets.seal(&place(row, column), b"");
        rows.iter()
            .zip(groups)
            .map(|(row, group)| {
                Ok(Entered {
                    person: StaffId::from_bytes(*row.as_bytes()).map_err(|_| Fault::Damaged)?,
                    group,
                    sealed: [
                        empty(*row, "name")?,
                        empty(*row, "work_email")?,
                        empty(*row, "work_phone")?,
                    ],
                })
            })
            .collect()
    }

    fn entered_keys(
        &self,
        keys: &[StaffKey],
        models: &[(Vec<u8>, String)],
    ) -> Result<Vec<EnteredKey>, Fault> {
        keys.iter()
            .map(|key| {
                let credential = key.credential().to_vec();
                let model = models.iter().find(|(id, _)| *id == credential);
                let (_, model) = model.ok_or(StaffError::KeyNotAccepted)?;
                let public =
                    PersonKey::new(key.public()).map_err(|_| StaffError::KeyNotAccepted)?;
                Ok(EnteredKey {
                    person: StaffId::parse(&key.staff().write())
                        .map_err(|_| StaffError::KeyNotAccepted)?,
                    id: CredentialId::new(&*self.clock, &*self.random),
                    thumbprint: *public.thumbprint().as_bytes(),
                    public: key.public().to_vec(),
                    days: (key.first_day().write(), key.last_day().write()),
                    model: model.clone(),
                    credential,
                })
            })
            .collect()
    }
}

/// Enters the persons of the list that was just taken in this transaction, with their keys.
async fn enter(
    tx: &mut kit_db::Tx<'_>,
    persons: &[Entered],
    keys: &[EnteredKey],
) -> Result<(), Fault> {
    for one in persons {
        let [name, email, phone] = &one.sealed;
        let params = (
            staff_row(one.person),
            one.group,
            name.as_slice(),
            email.as_slice(),
            phone.as_slice(),
        );
        match tx
            .optional::<CeremonyPerson>(params)
            .await?
            .ok_or(Fault::Damaged)?
            .0
            .as_str()
        {
            "new" | "known" => {}
            _ => return Err(Fault::Damaged),
        }
    }
    for key in keys {
        let params = (
            staff_row(key.person),
            RowId::new(key.id.to_bytes()),
            key.credential.as_slice(),
            key.public.as_slice(),
            key.thumbprint.as_slice(),
            key.model.as_str(),
            key.days.0.as_str(),
            key.days.1.as_str(),
        );
        match tx
            .optional::<CeremonyKey>(params)
            .await?
            .ok_or(Fault::Damaged)?
            .0
            .as_str()
        {
            "new" => key_changed(tx, (key.person, key.id), "added").await?,
            "kept" => {}
            "taken" => return Err(StaffError::KeyNotAccepted.into()),
            _ => return Err(Fault::Damaged),
        }
    }
    for one in persons {
        let params = (staff_row(one.person),);
        let word = tx
            .optional::<CeremonyActivate>(params)
            .await?
            .ok_or(Fault::Damaged)?;
        if word.0 == "new" {
            let step = (Some(StaffPersonState::Invited), StaffPersonState::Active);
            person_changed(tx, one.person, step, "ceremony").await?;
        }
    }
    Ok(())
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
    /// Takes the next list of a key ceremony, enters its persons and keys, and gives the keys.
    /// It is taken only with the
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
        let persons = self.0.entered_persons(&rows, &groups)?;
        let entered = self.0.entered_keys(&keys, ceremony.models)?;
        self.0.boundaries.step_boundary(Boundary::new(
            "staff.TakeCeremonyList",
            "take 1",
            Moment::BeforeChange,
        ));
        let cause = Cause::operation("staff.TakeCeremonyList");
        ctx.transaction_boxed(cause, |tx| {
            let (before, rows, groups) = (&before, &rows, &groups);
            let (persons, entered) = (&persons, &entered);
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
                    "ok" => enter(tx, persons, entered).await,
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

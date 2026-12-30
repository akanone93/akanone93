// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The persons who confirm one content for a company (MOV-056, MOV-080): every one signs the
//! same bytes, each person and each key counts once, and the directory says whether they may.

use kit_contract::{Approved, Strength};
use kit_db::{Context, Digest, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::PartyId;

use crate::engine::{Fault, row};
use crate::ports::{COMPANY, COMPANY_ALONE};
use crate::queries::{HashOf, PutApprovals};
use crate::submit::bytes;
use crate::{Engine, MovementError, MovementEvidence};

/// The most persons that a rule can ask for.
pub(crate) const MOST: u32 = 20;

/// Persons who have confirmed one content, in the columns of the database.
pub(crate) struct Persons {
    pub(crate) ids: Vec<RowId>,
    pub(crate) parties: Vec<String>,
    pub(crate) keys: Vec<String>,
    /// The same persons for the directory.
    pub(crate) who: Vec<PartyId>,
    pub(crate) hash: [u8; 32],
}

impl Persons {
    fn add(&mut self, party: PartyId, approved: &Approved, key: String) {
        self.ids.push(row(approved.id().to_bytes()));
        self.parties.push(party.to_string());
        self.keys.push(key);
        self.who.push(party);
    }
}

/// The confirmation that the request layer has checked: whose it is, and the key that signed.
/// Only an operation that names an approval for its caller has one.
pub(crate) struct First<'a> {
    pub(crate) party: PartyId,
    pub(crate) approved: &'a Approved,
    pub(crate) key: &'a str,
}

/// What the persons of a company must have confirmed.
pub(crate) struct Same<'a> {
    pub(crate) act: &'a str,
    pub(crate) content: &'a str,
    pub(crate) strength: Strength,
    pub(crate) operation: &'static str,
}

impl Engine {
    /// Has every confirmation beside the first one checked, and compares all of them with the
    /// one content. Asked before a transaction.
    pub(crate) async fn persons(
        &self,
        ctx: &mut Context,
        same: &Same<'_>,
        first: Option<First<'_>>,
        rest: &[MovementEvidence],
    ) -> Result<Persons, Fault> {
        let wrong = || Fault::from(MovementError::ApprovalInvalid);
        let content = same.content;
        let hash = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<HashOf>((content,))))
            .await?;
        let hash = *hash.ok_or(Fault::Damaged("hash"))?.0.as_bytes();
        let fits = |approved: &Approved| {
            bytes(approved.content().as_str()) == Some(hash)
                && approved.act().as_str() == same.act
                && approved.strength() >= same.strength
        };
        if rest.len() > usize::try_from(MOST).unwrap_or_default() {
            return Err(wrong());
        }
        let mut persons = Persons {
            ids: Vec::new(),
            parties: Vec::new(),
            keys: Vec::new(),
            who: Vec::new(),
            hash,
        };
        // The key as each evidence names it; two persons never share one.
        let mut named = Vec::new();
        if let Some(first) = first {
            named.push(first.key);
            if !fits(first.approved) {
                return Err(wrong());
            }
            persons.add(first.party, first.approved, first.key.to_owned());
        }
        for evidence in rest {
            if let Some(key) = &evidence.key {
                if named.contains(&key.as_str()) {
                    return Err(wrong());
                }
                named.push(key.as_str());
            }
            let confirmers = self.confirmers.as_ref();
            let confirmers = confirmers.ok_or(Fault::General(GeneralError::FeatureDisabled))?;
            let checked = confirmers.check(evidence, content, same.operation).await;
            let checked = checked.map_err(|refused| Fault::Pin(Box::new(refused)))?;
            let key = checked.key.as_str().to_owned();
            let again = persons.who.contains(&checked.party) || persons.keys.contains(&key);
            if again || !fits(&checked.approved) {
                return Err(wrong());
            }
            persons.add(checked.party, &checked.approved, key);
        }
        if persons.who.is_empty() {
            return Err(wrong());
        }
        Ok(persons)
    }

    /// Every one of them may confirm for this company, now.
    pub(crate) async fn may_all(
        &self,
        tx: &mut Tx<'_>,
        company: PartyId,
        persons: &Persons,
    ) -> Result<(), Fault> {
        for person in &persons.who {
            let directory = &self.parts.directory;
            if !directory.may_decide(tx, company, COMPANY, *person).await? {
                return Err(MovementError::ApprovalInvalid.into());
            }
        }
        Ok(())
    }

    /// One person alone is enough only if the directory says so for this company.
    pub(crate) async fn enough_persons(
        &self,
        tx: &mut Tx<'_>,
        company: PartyId,
        persons: &Persons,
    ) -> Result<(), Fault> {
        let directory = &self.parts.directory;
        match persons.who.as_slice() {
            [] => Err(MovementError::ApprovalInvalid.into()),
            [alone]
                if !directory
                    .may_decide(tx, company, COMPANY_ALONE, *alone)
                    .await? =>
            {
                Err(MovementError::ApprovalInvalid.into())
            }
            _ => Ok(()),
        }
    }
}

/// Keeps the approvals. A used one, a person or a key that stands there already with another
/// approval, and other content are refused by the database.
pub(crate) async fn keep(
    tx: &mut Tx<'_>,
    (mandate, container): (Option<RowId>, Option<RowId>),
    persons: &Persons,
) -> Result<(), Fault> {
    let asked = (
        mandate,
        container,
        &persons.ids[..],
        &persons.parties[..],
        &persons.keys[..],
        Digest::new(persons.hash),
    );
    match tx.optional::<PutApprovals>(asked).await {
        Ok(Some((true,))) => Ok(()),
        Ok(_) | Err(kit_db::DbError::Refused { .. }) => Err(MovementError::ApprovalInvalid.into()),
        Err(other) => Err(other.into()),
    }
}

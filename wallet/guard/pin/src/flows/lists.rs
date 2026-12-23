// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `pin.ApplyEntries`: entries of the signed lists. The signatures of every entry are checked
//! here, whoever brings it.

use proofs::{Hash, Instant, StaffKind, StopAction, Usage, Word as _};

use crate::listed::{Listed, name};
use crate::request::{List, ListChange, ListEntry};
use crate::service::PinService;
use crate::staff::{Order, Signer, check};
use crate::store::lists::{self, Ending, StaffKey};
use crate::store::{Tx, lock_lists};
use crate::{Guard, KeyService, PinError, Source};

/// The most entries of one call.
const MOST: usize = 100;

const ADMINISTER: &str = "wallet.staff.administer";
const CONFIRMERS: &str = "wallet.identity.confirmers";
const SETTINGS: &str = "wallet.config.approve";
const LIFT: &str = "wallet.watch.lift";

impl<K: KeyService, G: Guard, S: Source> PinService<K, G, S> {
    /// Takes entries of the signed lists in their order: all are stored or none. Returns how
    /// many; one that was taken before counts too.
    ///
    /// # Errors
    /// [`PinError::ProofInvalid`] for an entry without its signatures, in another form, outside
    /// of the bounds of the program, or that brings back what has ended.
    pub async fn apply_entries(&self, entries: &[ListEntry]) -> Result<u32, PinError> {
        if entries.is_empty() || entries.len() > MOST {
            return Err(PinError::ProofInvalid);
        }
        let now = self.source.now()?;
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        lock_lists(&tx).await?;
        let mut applied = 0_u32;
        for entry in entries {
            let content = Hash::of(&entry.content);
            if lists::note(&tx, content, name(entry.list), now).await? {
                self.apply(&tx, entry, now).await?;
            }
            applied = applied.saturating_add(1);
        }
        tx.commit().await?;
        Ok(applied)
    }

    async fn apply(&self, tx: &Tx<'_>, entry: &ListEntry, now: Instant) -> Result<(), PinError> {
        if entry.list == List::Stop {
            return self.apply_stop(tx, entry, now).await;
        }
        let listed = Listed::read(entry.list, entry.change, &entry.content);
        let listed = listed.ok_or(PinError::ProofInvalid)?;
        let object = listed.object();
        let order = Order {
            kind: match listed {
                Listed::Setting { .. } => StaffKind::Config,
                _ => StaffKind::Access,
            },
            op: None,
            object: &object,
            complete: &entry.content,
        };
        let signers = check(tx, &entry.signatures, &order, &self.setup.places, now).await?;
        let is_stored = match &listed {
            Listed::AddStaffKey(key) => {
                may_add(tx, key, &signers).await? && lists::add_staff_key(tx, key).await?
            }
            Listed::EndStaffKey(kid) => {
                signers.iter().any(|signer| signer.has(ADMINISTER))
                    && lists::end(tx, Ending::StaffKey(kid), now).await?
            }
            Listed::AddConfirmer { key, party } => {
                are_two(&signers, CONFIRMERS, false)
                    && lists::add_confirmer(tx, *key, party).await?
            }
            Listed::EndConfirmer(key) => {
                are_two(&signers, CONFIRMERS, false)
                    && lists::end(tx, Ending::Confirmer(*key), now).await?
            }
            Listed::AddConnectorKey(key) => {
                are_two(&signers, ADMINISTER, true) && lists::add_connector_key(tx, key).await?
            }
            Listed::EndConnectorKey(kid) => {
                signers.iter().any(|signer| signer.has(ADMINISTER))
                    && lists::end(tx, Ending::ConnectorKey(kid), now).await?
            }
            Listed::Setting {
                name,
                version,
                value,
            } => {
                let mut settings = lists::settings(tx).await?;
                are_two(&signers, SETTINGS, false)
                    && settings.set(name, value).is_ok()
                    && lists::add_setting(tx, name, *version, value, now).await?
            }
        };
        if is_stored {
            Ok(())
        } else {
            Err(PinError::ProofInvalid)
        }
    }

    /// The word of the watch alone stops and tightens. A lift needs two members of staff as
    /// well, who have signed over exactly this order.
    async fn apply_stop(
        &self,
        tx: &Tx<'_>,
        entry: &ListEntry,
        now: Instant,
    ) -> Result<(), PinError> {
        let text = std::str::from_utf8(&entry.content).map_err(|_| PinError::ProofInvalid)?;
        let statement = self
            .from_watch(text, now)
            // The table of orders is the register: it takes each name and number once.
            .and_then(|statement| statement.use_once(Usage::First))
            .map_err(|_| PinError::ProofInvalid)?;
        let (stop, id) = (statement.body(), statement.common().jti.as_str());
        if entry.change != ListChange::Add {
            return Err(PinError::ProofInvalid);
        }
        if stop.action == StopAction::Lift {
            let order = Order {
                kind: StaffKind::StopLift,
                op: None,
                object: id,
                complete: &entry.content,
            };
            let signers = check(tx, &entry.signatures, &order, &self.setup.places, now).await?;
            if !are_two(&signers, LIFT, true) {
                return Err(PinError::ProofInvalid);
            }
        }
        let order = lists::Order {
            id,
            number: stop.n,
            action: stop.action.write(),
            scope: stop.scope.write(),
            level: stop.level,
            until: stop.until,
        };
        if lists::add_stop(tx, &order).await? {
            Ok(())
        } else {
            Err(PinError::ProofInvalid)
        }
    }
}

/// Two different persons with the right: the first has prepared, a later one approves.
/// `in_console` asks for the second look: the approving signature is given in the safety
/// console.
fn are_two(signers: &[Signer], right: &str, in_console: bool) -> bool {
    let Some((first, others)) = signers.split_first() else {
        return false;
    };
    first.has(right)
        && others.iter().any(|other| {
            other.key.staff != first.key.staff
                && other.has(right)
                && (other.in_console || !in_console)
        })
}

/// The first key of a person needs two administrators, and only a person whom the list has
/// never held can have a first key. A further key is signed by the person with a key that still
/// counts and by an administrator, and it brings no right that the person does not have.
async fn may_add(tx: &Tx<'_>, key: &StaffKey, signers: &[Signer]) -> Result<bool, PinError> {
    if key.from >= key.until {
        return Ok(false);
    }
    let Some(rights) = lists::rights_of(tx, &key.staff).await? else {
        return Ok(are_two(signers, ADMINISTER, true));
    };
    let person = signers.iter().any(|signer| signer.key.staff == key.staff);
    let administrator = signers
        .iter()
        .any(|signer| signer.key.staff != key.staff && signer.has(ADMINISTER));
    let same_rights = key.rights.iter().all(|right| rights.contains(right));
    Ok(person && administrator && same_rights)
}

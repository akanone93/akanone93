// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The name check (TRF-011 to TRF-015). No answer, an old answer and an answer for other
//! details are never taken as a match.

use kit_contract::PersonalText;
use kit_db::{Cause, Context, Digest, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, PayeeId};

use crate::fault::{Fault, invalid};
use crate::module::TransferModule;
use crate::once::Once;
use crate::ports::{Checked, Down, Outside, Reported};
use crate::queries::{CheckById, InsertCheck, SetLastCheck};
use crate::receiver::{Details, Target};
use crate::records::{bytes, instant, result, uuid};
use crate::{
    TransferError, TransferEvent, TransferNameCheck, TransferNameResult, TransferPayeeChecked,
};

/// A name has at most this many characters; the registered names are shorter.
const NAME_LENGTH: usize = 140;

/// A stored check.
pub(crate) struct Stored {
    pub(crate) id: String,
    pub(crate) result: TransferNameResult,
    checked_ref: Option<String>,
    returned_ref: Option<String>,
    returned_hash: Option<Digest>,
    target_hash: Digest,
    name_hash: Option<Digest>,
    age_ms: i64,
    at: String,
    pub(crate) payee_id: String,
}

impl Stored {
    /// Whether the name of the payee is known, typed by the sender or told by the network.
    pub(crate) const fn named(&self) -> bool {
        self.name_hash.is_some() || self.returned_ref.is_some()
    }

    fn mismatch(&self) -> bool {
        needs_confirmation(self.result)
    }
}

/// Whether the sender has to confirm a result a second time (TRF-012).
pub(crate) const fn needs_confirmation(result: TransferNameResult) -> bool {
    matches!(
        result,
        TransferNameResult::CloseMatch | TransferNameResult::NoMatch
    )
}

/// What the other side answered now.
struct Outcome {
    result: TransferNameResult,
    returned: Option<String>,
}

/// The name of a request, within its length.
pub(crate) fn typed(name: Option<&PersonalText>) -> Result<Option<String>, Fault> {
    let name = name.map(|n| n.reveal_for(&crate::receiver::Looking).trim().to_owned());
    match name {
        Some(n) if n.is_empty() || n.chars().count() > NAME_LENGTH => Err(invalid("name")),
        other => Ok(other),
    }
}

impl<O: Outside> TransferModule<O> {
    pub(crate) async fn stored_check(&self, ctx: &mut Context, id: &str) -> Result<Stored, Fault> {
        let row_id = RowId::new(bytes(id)?);
        let row = ctx
            .read_boxed(|rx| Box::pin(async move { rx.optional::<CheckById>((row_id,)).await }))
            .await?;
        let (word, checked_ref, returned_ref, returned_hash, target_hash, name_hash, age, at, of) =
            row.ok_or(Fault::Damaged("check"))?;
        Ok(Stored {
            id: id.to_owned(),
            result: result(&word)?,
            checked_ref,
            returned_ref,
            returned_hash,
            target_hash,
            name_hash,
            age_ms: age,
            at,
            payee_id: of,
        })
    }

    /// The check as it goes to the sender; the right name only for a close match.
    pub(crate) async fn check_view(&self, check: &Stored) -> Result<TransferNameCheck, Fault> {
        let mut correct_name = None;
        if check.result == TransferNameResult::CloseMatch {
            let reference = check
                .returned_ref
                .as_deref()
                .ok_or(Fault::Damaged("check"))?;
            let name = self.note(reference).await?;
            correct_name = Some(PersonalText::new(name));
        }
        Ok(TransferNameCheck {
            check_id: uuid(bytes(&check.id)?)?,
            result: check.result,
            correct_name,
            checked_at: instant(&check.at)?,
        })
    }

    /// The name that the customer typed for this check.
    pub(crate) async fn typed_name(&self, check: &Stored) -> Result<Option<String>, Fault> {
        match &check.checked_ref {
            Some(reference) => self.note(reference).await.map(Some),
            None => Ok(None),
        }
    }

    async fn note(&self, reference: &str) -> Result<String, Fault> {
        let texts = self.outside.notes(&[reference]).await?;
        texts
            .into_iter()
            .next()
            .flatten()
            .ok_or(Fault::Damaged("note"))
    }

    /// Asks the other side; a party that does not answer in time has answered nothing.
    async fn ask(&self, details: &Details, name: Option<&str>) -> Result<Outcome, Fault> {
        let limit = self.rules().check_timeout;
        let answer = match details {
            Details::Person(party) => match name {
                None => Ok(Checked::NoMatch(None)),
                Some(name) => {
                    let asked = self.outside.compare_name(party, name);
                    let asked = tokio::time::timeout(limit, asked).await;
                    asked.unwrap_or(Ok(Checked::NoAnswer))
                }
            },
            Details::Account(account) => {
                let asked = self.outside.check_payee(account, name);
                let asked = tokio::time::timeout(limit, asked).await;
                asked.unwrap_or(Ok(Checked::NoAnswer))
            }
        };
        let answer = answer.unwrap_or(Checked::NoAnswer);
        let own = matches!(details, Details::Person(_));
        let (result, returned) = match answer {
            Checked::Match(returned) if name.is_some() => (TransferNameResult::Match, returned),
            Checked::Match(returned) | Checked::NoMatch(returned) => {
                (TransferNameResult::NoMatch, returned)
            }
            Checked::CloseMatch(right) if name.is_some() => {
                (TransferNameResult::CloseMatch, Some(right))
            }
            Checked::CloseMatch(right) => (TransferNameResult::NoMatch, Some(right)),
            // A registered name can always be compared.
            Checked::NotOffered if own => (TransferNameResult::NoMatch, None),
            Checked::NotOffered => (TransferNameResult::NotPossible, None),
            Checked::NoAnswer => (TransferNameResult::Timeout, None),
        };
        Ok(Outcome { result, returned })
    }

    /// Whether the register of reported accounts was asked and knows nothing of this account.
    /// A reported account stops the payment; no answer is unknown and never clean (TRF-084).
    pub(crate) async fn looked_up(&self, target: &Target) -> Result<bool, Fault> {
        let Details::Account(account) = &target.details else {
            return Ok(true);
        };
        let asked = self.outside.reported(account);
        let limit = self.rules().check_timeout;
        match tokio::time::timeout(limit, asked).await {
            Ok(Ok(Reported::NoRegister | Reported::NoEntry)) => Ok(true),
            // Until `risk` knows the fact, a suspicion is no less than a certainty.
            Ok(Ok(Reported::Suspected | Reported::Confirmed)) => {
                Err(TransferError::PayeeNotUsable.into())
            }
            Ok(Err(Down)) | Err(_) => Ok(false),
        }
    }

    fn target_hash(&self, target: &Target) -> Digest {
        let (party, bank, number) = match &target.details {
            Details::Person(party) => (party.as_str(), "", ""),
            Details::Account(a) => ("", a.bank_code.as_str(), a.number.as_str()),
        };
        let wallet = target.wallet.as_ref().map_or("", |w| w.wallet_id.as_str());
        let hashed = [party, wallet, bank, number].map(str::as_bytes);
        Digest::new(self.keys.hash("target", &hashed))
    }

    /// The check that counts for this payee now, made where one is due (TRF-011).
    pub(crate) async fn name_check(
        &self,
        ctx: &mut Context,
        party: &str,
        once: &Once,
        target: &Target,
        name: Option<&str>,
    ) -> Result<Stored, Fault> {
        let current = match &target.payee.last_check {
            Some(id) => Some(self.stored_check(ctx, id).await?),
            None => None,
        };
        let target_hash = self.target_hash(target);
        let name_hash = name.map(|n| Digest::new(self.keys.hash("typed", &[n.as_bytes()])));
        let same_details = current
            .as_ref()
            .is_some_and(|c| c.target_hash == target_hash);
        let age_limit = self.rules().check_max_age.as_millis();
        let due = current.as_ref().is_none_or(|c| {
            u128::try_from(c.age_ms).map_or(true, |age| age >= age_limit)
                || !same_details
                || c.result == TransferNameResult::Timeout
                || name_hash.is_some_and(|hash| c.name_hash != Some(hash))
        });
        let own = matches!(target.details, Details::Person(_));
        let current = match current {
            Some(check) if !due && !own => return Ok(check),
            other => other,
        };
        let stored_name = match (name, current.as_ref().and_then(|c| c.checked_ref.clone())) {
            (None, Some(reference)) => Some(self.note(&reference).await?),
            _ => None,
        };
        let asked = name.map(str::to_owned).or(stored_name);
        let outcome = self.ask(&target.details, asked.as_deref()).await?;
        let returned_hash = outcome
            .returned
            .as_ref()
            .map(|n| Digest::new(self.keys.hash("name", &[n.as_bytes()])));
        let no_answer = outcome.result == TransferNameResult::Timeout;
        if let Some(check) = current {
            // A registered name is compared each time; the stored result stays while the
            // same comes out. No answer never replaces a mismatch for the same details.
            let unchanged = !due
                && (no_answer
                    || (check.result == outcome.result && check.returned_hash == returned_hash));
            if unchanged || (no_answer && same_details && check.mismatch()) {
                return Ok(check);
            }
            if no_answer && self.rules().stop_on_timeout {
                return Err(TransferError::NameCheckUnavailable.into());
            }
            let fresh = Fresh {
                outcome,
                returned_hash,
                target_hash,
                name_hash: name_hash.or(check.name_hash),
                checked_ref: check.checked_ref,
                shared: false,
            };
            return self
                .store_check(ctx, party, once, target, name, fresh)
                .await;
        }
        if no_answer && self.rules().stop_on_timeout {
            return Err(TransferError::NameCheckUnavailable.into());
        }
        let fresh = Fresh {
            outcome,
            returned_hash,
            target_hash,
            name_hash,
            checked_ref: None,
            shared: false,
        };
        self.store_check(ctx, party, once, target, name, fresh)
            .await
    }

    /// The check for a payment that somebody else asked for: no name was typed, so none is
    /// compared and the payer is warned. A mismatch of these details stays and refuses.
    pub(crate) async fn check_without_name(
        &self,
        ctx: &mut Context,
        party: &str,
        once: &Once,
        target: &Target,
    ) -> Result<Stored, Fault> {
        let target_hash = self.target_hash(target);
        if let Some(id) = &target.payee.last_check {
            let current = self.stored_check(ctx, id).await?;
            if current.target_hash == target_hash {
                if current.mismatch() {
                    return Err(TransferError::NameConfirmationNeeded.into());
                }
                return Ok(current);
            }
        }
        let fresh = Fresh {
            outcome: Outcome {
                result: TransferNameResult::NotPossible,
                returned: None,
            },
            returned_hash: None,
            target_hash,
            name_hash: None,
            checked_ref: None,
            // Two payments at the same moment share it, so that neither replaces the other's.
            shared: true,
        };
        self.store_check(ctx, party, once, target, None, fresh)
            .await
    }

    async fn note_of(&self, party: &str, once: &Once, text: &str) -> Result<String, Fault> {
        let request = once.derive(&self.keys, "note");
        let key = self.keys.short("note", &[&request, text.as_bytes()]);
        let reference = self.outside.put_note(party, text, key).await?;
        kit_ids::PrivateTextId::parse(&reference).map_err(|_| Fault::Damaged("reference"))?;
        Ok(reference)
    }

    async fn store_check(
        &self,
        ctx: &mut Context,
        party: &str,
        once: &Once,
        target: &Target,
        name: Option<&str>,
        fresh: Fresh,
    ) -> Result<Stored, Fault> {
        let checked_ref = match name {
            Some(name) => Some(self.note_of(party, once, name).await?),
            None => fresh.checked_ref.clone(),
        };
        let returned_ref = match &fresh.outcome.returned {
            Some(returned) => Some(self.note_of(party, once, returned).await?),
            None => None,
        };
        let request = if fresh.shared {
            self.keys.short("unnamed", &[target.payee.id.as_bytes()])
        } else {
            once.derive(&self.keys, "check")
        };
        let result = fresh.outcome.result;
        let none = [0_u8; 32];
        let identity: [&[u8]; 5] = [
            &request,
            fresh.target_hash.as_bytes().as_slice(),
            fresh
                .name_hash
                .as_ref()
                .map_or(&none, Digest::as_bytes)
                .as_slice(),
            result.code().as_bytes(),
            fresh
                .returned_hash
                .as_ref()
                .map_or(&none, Digest::as_bytes)
                .as_slice(),
        ];
        let id = self.keys.short("check", &identity);
        let text_id = uuid(id)?.as_str().to_owned();
        let row_id = RowId::new(id);
        let payee = target.payee.id.as_str();
        let event = TransferEvent::PayeeChecked(TransferPayeeChecked {
            payee_id: PayeeId::parse(payee).map_err(|_| Fault::Damaged("payee"))?,
            result,
            check_id: uuid(id)?,
        });
        PartyId::parse(party).map_err(|_| Fault::Damaged("party"))?;
        let (checked, returned) = (&checked_ref, &returned_ref);
        let (fresh, event) = (&fresh, &event);
        self.boundaries.step_boundary(Boundary::new(
            "transfer.CheckPayee",
            "store_check",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("transfer.CheckPayee"), |tx| {
            Box::pin(async move {
                let added = tx
                    .run::<InsertCheck>((
                        row_id,
                        payee,
                        party,
                        result.code(),
                        checked.as_deref(),
                        returned.as_deref(),
                        fresh.returned_hash,
                        fresh.target_hash,
                        fresh.name_hash,
                    ))
                    .await?;
                if added > 0 {
                    kit_events::write(tx, payee, event).await?;
                }
                tx.run::<SetLastCheck>((payee, row_id)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        self.stored_check(ctx, &text_id).await
    }
}

/// A check that is about to be stored.
struct Fresh {
    outcome: Outcome,
    returned_hash: Option<Digest>,
    target_hash: Digest,
    name_hash: Option<Digest>,
    checked_ref: Option<String>,
    /// The same check for every request, not one of this request only.
    shared: bool,
}

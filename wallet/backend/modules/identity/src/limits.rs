// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `identity.attemptLimits`: by phone number, phone, network address and cell, and the word to
//! `risk` when one phone tries many numbers or many phones try one (`IDN-120`).
//!
//! Counts are always taken in one order: number or phone, then address, then cell.

use kit_contract::{Hash, PersonalText};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::SessionId;

use crate::codes::{digits, within};
use crate::module::{Fault, SignIn};
use crate::queries::{AddPair, CountAttempt, ForgetAttempts, ForgetPairs, ForgetRates};
use crate::{IdentityAttemptSpread, IdentityAttemptsSpread, IdentityEvent};

/// From how many different numbers of one phone, or phones of one number, within an hour `risk`
/// is told.
const SPREAD: i32 = 3;

/// Counts one attempt and refuses beyond the limit. A refusal that rolls the transaction back
/// leaves the count at its limit, so the next one is refused too.
pub(crate) async fn attempt(
    tx: &mut Tx<'_>,
    kind: &str,
    key: &[u8; 32],
    limit: i32,
) -> Result<(), Fault> {
    let counted = tx.optional::<CountAttempt>((kind, &key[..])).await?;
    within(counted.map_or(i32::MAX, |(count,)| count), limit)
}

impl<P: Send + Sync, O: Send + Sync> SignIn<P, O> {
    /// The key under which a network address is counted. Callers whose address is not known
    /// share one count: not knowing never gives more room.
    pub(crate) fn address_key(&self, network: Option<&Hash>) -> [u8; 32] {
        match network {
            Some(network) => self.secrets.hash("address", &[network.as_str().as_bytes()]),
            None => self.secrets.hash("address", &[]),
        }
    }

    /// An attempt of a caller who is not a trusted phone, counted for the network address.
    pub(crate) async fn address_attempt(
        &self,
        tx: &mut Tx<'_>,
        network: Option<&Hash>,
    ) -> Result<(), Fault> {
        let key = self.address_key(network);
        attempt(tx, "address", &key, self.settings.address_attempts).await
    }

    /// Notes that this phone tried this number. The third different number of a phone and the
    /// third different phone of a number are told to `risk`, without the number; the note and
    /// the event are committed, whatever becomes of the request.
    pub(crate) async fn note_pair(
        &self,
        ctx: &mut Context,
        session: SessionId,
        phone_key: &[u8],
        number: &PersonalText,
    ) -> Result<(), Fault> {
        let phone = self.secrets.hash("phone-key", &[phone_key]);
        let number = self.secrets.hash("number", &[digits(number).as_bytes()]);
        let thumbprint = crate::newphone::thumbprint_of(phone_key)?;
        self.boundaries.step_boundary(Boundary::new(
            "identity.limits",
            "note_pair 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.RegisterDevice"), |tx| {
            let thumbprint = thumbprint.clone();
            Box::pin(async move {
                let new = tx.optional::<AddPair>((&phone[..], &number[..])).await?;
                if new.is_none() {
                    return Ok::<_, Fault>(());
                }
                let lines = [
                    ("phone_numbers", &phone, IdentityAttemptSpread::ManyNumbers),
                    ("number_phones", &number, IdentityAttemptSpread::ManyPhones),
                ];
                for (kind, key, spread) in lines {
                    let row = tx.optional::<CountAttempt>((kind, &key[..])).await?;
                    if row.is_some_and(|(count,)| count == SPREAD) {
                        let event = IdentityEvent::AttemptsSpread(IdentityAttemptsSpread {
                            spread,
                            session_id: session,
                            phone_thumbprint: thumbprint.clone(),
                        });
                        kit_events::write(tx, session.to_string(), &event).await?;
                    }
                }
                Ok(())
            })
        })
        .await
    }

    /// Forgets the counts of network addresses and the pairs of phone and number whose hour is
    /// over, and returns how many; the program calls it for as long as it runs.
    ///
    /// # Errors
    /// Every `DbError` of the transaction.
    pub async fn forget_attempts(&self, ctx: &mut Context) -> Result<usize, kit_db::DbError> {
        self.boundaries.step_boundary(Boundary::new(
            "identity.limits",
            "forget_attempts 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("identity.ForgetAttempts"), |tx| {
            Box::pin(async move {
                let counts = tx.take::<ForgetAttempts>(()).await?.len();
                let pairs = tx.take::<ForgetPairs>(()).await?.len();
                let rates = tx.take::<ForgetRates>(()).await?.len();
                Ok(counts.saturating_add(pairs).saturating_add(rates))
            })
        })
        .await
    }
}

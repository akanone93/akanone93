// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The keys of partners (`MKT-120`) and their signed server calls (`MKT-121`). Only public
//! parts reach this module, and it signs nothing.

use kit_contract::{Admitted, Hash, Strength, Wire};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, PartnerId};

use crate::module::{is_staff, one_row};
use crate::once::Once;
use crate::queries::{AddKey, EndKey, ForgetCalls, KeysOf, PublicKey, TakeCall};
use crate::{Fault, MarketError, MarketModule, RotateKeyRequest, RotateKeyResponse, op};

/// Seconds by which the clock of a partner may differ.
const SKEW_SECONDS: i64 = 300;

/// A server call of a partner as the gateway received it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartnerCall {
    /// Which key.
    pub fingerprint: Hash,
    /// When the partner signed.
    pub signed_at: Instant,
    /// The idempotency key.
    pub key: String,
    /// The address that was called.
    pub address: String,
    /// Hash of the body.
    pub body: Hash,
    /// The signature over [`PartnerCall::signed_text`].
    pub signature: Vec<u8>,
}

impl PartnerCall {
    /// What the partner signs.
    #[must_use]
    pub fn signed_text(&self) -> String {
        format!(
            "{}\n{}\n{}\n{}",
            self.signed_at,
            self.key,
            self.address,
            self.body.as_str()
        )
    }
}

fn refused() -> Fault {
    MarketError::PartnerRequestRefused.into()
}

impl MarketModule {
    /// Takes a signed call and says which partner made it. A wrong signature or address, a
    /// time outside the window, a replay and a key that has ended are refused alike.
    ///
    /// # Errors
    /// `WLT-2230`, and those of the database.
    pub async fn partner_call(
        &self,
        ctx: &mut Context,
        call: &PartnerCall,
    ) -> Result<PartnerId, Fault> {
        if self.settings.partner_address.as_deref() != Some(call.address.as_str()) {
            return Err(refused());
        }
        let print = call.fingerprint.as_str();
        let row = ctx
            .read_boxed(|rx| Box::pin(async move { rx.optional::<PublicKey>((print,)).await }))
            .await?;
        let public = row.and_then(|row| row.0).ok_or_else(refused)?;
        self.boundaries.step_boundary(Boundary::new(
            "market.partnerCall",
            "verify",
            Moment::BeforeSending,
        ));
        let text = call.signed_text();
        let holds = self.outside.verifies(&public, &text, &call.signature).await;
        if holds != Ok(Some(true)) {
            return Err(refused());
        }
        let at = call.signed_at.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "market.partnerCall",
            "take",
            Moment::BeforeChange,
        ));
        let row = ctx
            .transaction_boxed(Cause::event("market.partnerCall"), |tx| {
                let at = &at;
                Box::pin(async move {
                    let values = (print, &**at, &*call.key, SKEW_SECONDS);
                    Ok::<_, Fault>(tx.optional::<TakeCall>(values).await?)
                })
            })
            .await?;
        let partner = row.and_then(|row| row.0).ok_or_else(refused)?;
        PartnerId::parse(&partner).map_err(|_| Fault::Damaged("partner"))
    }

    /// Deletes the signed calls that can no longer be repeated, at most a batch in one run;
    /// returns how many.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn forget_calls(&self, ctx: &mut Context) -> Result<usize, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.forgetCalls",
            "delete",
            Moment::BeforeChange,
        ));
        let row = ctx
            .transaction_boxed(Cause::job("market.forgetCalls"), |tx| {
                Box::pin(
                    async move { Ok::<_, Fault>(tx.optional::<ForgetCalls>((10_000,)).await?) },
                )
            })
            .await?;
        Ok(row.map_or(0, |row| usize::try_from(row.0).unwrap_or(usize::MAX)))
    }

    /// Adds a key, ends a key, or both. A new one needs `approve+` of two persons of the
    /// partner, each with `company.partner.approve`; the staff only end keys.
    pub(crate) async fn change_key(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RotateKey>,
        request: &RotateKeyRequest,
    ) -> Result<RotateKeyResponse, Fault> {
        let id = request.partner_id.to_string();
        let person = if is_staff(admitted) {
            if request.add_public_key.is_some() {
                return Err(Fault::not_allowed());
            }
            None
        } else {
            let right = "company.partner.approve";
            let (organisation, person) = self.acting(admitted, right).await?;
            self.own_partner(tx, &id, organisation).await?;
            let strong = admitted
                .evidence()
                .approval()
                .is_some_and(|a| a.strength() == Strength::ApprovePlus);
            if request.add_public_key.is_some() && !strong {
                return Err(Fault::General(GeneralError::ApprovalRequired));
            }
            Some(person.to_string())
        };
        if request.add_public_key.is_none() && request.end_fingerprint.is_none() {
            return Err(Fault::invalid("add_public_key"));
        }
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let environment = request.environment.code();
        if let Some(print) = &request.end_fingerprint {
            let values = (&*id, environment, print.as_str());
            if tx.run::<EndKey>(values).await? == 0 {
                return Err(Fault::not_found());
            }
        }
        if let (Some(key), Some(person)) = (&request.add_public_key, &person) {
            let key = key.write();
            let key = key.as_str().ok_or(Fault::invalid("add_public_key"))?;
            let row = tx
                .optional::<AddKey>((&id, environment, key, person))
                .await?;
            match row.ok_or(Fault::Damaged("key"))?.0.as_str() {
                "ADDED" | "PROPOSED" => {}
                "ENDED" => return Err(Fault::not_found()),
                _ => return Err(Fault::invalid("add_public_key")),
            }
        }
        let rows = tx.all::<KeysOf>((&id, environment)).await?;
        let json = one_row(rows).ok_or(Fault::Damaged("keys"))?;
        let answer = crate::module::read_answer(&json)?;
        once.keep(tx, &answer).await?;
        Ok(answer)
    }
}

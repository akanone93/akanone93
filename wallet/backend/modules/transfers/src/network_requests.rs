// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Requests of the national network (TRF-066): one for each reference, shown, declined and
//! expired like any other. Paying one waits for `instant_out` of movement.

use kit_contract::PersonalText;
use kit_db::{Cause, Context};
use kit_money::Money;
use serde_json::json;

use crate::TransferRefusal;
use crate::fault::{Fault, invalid, not_found};
use crate::module::TransferModule;
use crate::ports::{BankAccount, Outside};
use crate::queries::AddNetworkRequest;
use crate::requests::{new_request_id, note_text, received};

/// What `payment_network.RequestPayment` reports.
pub struct NetworkRequest {
    /// The reference of the network.
    pub reference: String,
    /// The verified number of the customer who is asked.
    pub payer_phone: String,
    /// The account that is to be paid.
    pub account: BankAccount,
    /// The amount.
    pub amount: Money,
    /// The note of the other side.
    pub note: Option<PersonalText>,
}

impl<O: Outside> TransferModule<O> {
    /// Keeps a request of the network, once for its reference.
    ///
    /// # Errors
    /// Not found where no customer has the number; a limit for a payer who is flooded.
    pub async fn network_request(
        &self,
        ctx: &mut Context,
        asked: &NetworkRequest,
    ) -> Result<(), TransferRefusal> {
        Ok(self.keep_network_request(ctx, asked).await?)
    }

    async fn keep_network_request(
        &self,
        ctx: &mut Context,
        asked: &NetworkRequest,
    ) -> Result<(), Fault> {
        if asked.amount.minor_units() <= 0 {
            return Err(invalid("amount"));
        }
        let person = self.outside.by_phone(&asked.payer_phone).await?;
        let person = person.filter(|p| p.phones.contains(&asked.payer_phone));
        let payer = person.ok_or_else(not_found)?.party_id;
        let note = note_text(asked.note.as_ref())?;
        let key = |label: &str| self.keys.short(label, &[asked.reference.as_bytes()]);
        let account = self
            .outside
            .put_external_account(&payer, &asked.account, key("network_account"))
            .await?;
        let note_ref = match note {
            Some(text) => Some(
                self.outside
                    .put_note(&payer, &text, key("network_note"))
                    .await?,
            ),
            None => None,
        };
        let id = new_request_id(key("network_request"))?;
        let rules = self.rules();
        let row = json!({
            "id": id, "payer_party_id": payer, "payer_ref": account,
            "network_request_ref": asked.reference, "amount": asked.amount.minor_units(),
            "currency": asked.amount.currency().code(), "note_ref": note_ref,
            "lifetime": rules.request_lifetime.as_secs(),
        })
        .to_string();
        let (row, day) = (row.as_str(), i64::from(rules.requests_per_day));
        let (id, payer, amount) = (id.as_str(), payer.as_str(), asked.amount);
        ctx.transaction_boxed(Cause::job("transfer.NetworkRequest"), |tx| {
            Box::pin(async move {
                let word = tx.optional::<AddNetworkRequest>((row, day)).await?;
                match word.as_ref().map(|(word,)| word.as_str()) {
                    Some("stored") => received(tx, id, payer, "network", Some(amount)).await,
                    Some("known") => Ok(()),
                    _ => Err(crate::TransferError::RequestLimit.into()),
                }
            })
        })
        .await
    }
}

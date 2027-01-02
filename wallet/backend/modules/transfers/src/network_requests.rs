// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Requests of the national network (TRF-066): one for each reference, shown, declined and
//! expired like any other. Paying one waits for `instant_out` of movement.

use kit_contract::PersonalText;
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_money::Money;
use serde_json::json;

use crate::TransferRefusal;
use crate::answers::{Payable, Pays};
use crate::fault::{Fault, invalid, not_found, unbuilt};
use crate::load::hex_of;
use crate::module::TransferModule;
use crate::once::Once;
use crate::ports::{BankAccount, Endpoint, Outside, QuoteAsk};
use crate::prepare::{Plan, Source};
use crate::queries::{AddNetworkRequest, NetworkTerms};
use crate::receiver::Found;
use crate::requests::{new_request_id, note_text, received};
use crate::{TransferError, TransferRoute};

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
    /// Where a request of the network is paid to. One without its account stays refused.
    pub(crate) async fn network_terms(
        &self,
        ctx: &mut Context,
        id: &str,
        party: &str,
    ) -> Result<Pays, Fault> {
        let terms = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<NetworkTerms>((id, party))))
            .await?;
        let (account, reference, hash) = terms.ok_or_else(unbuilt)?;
        Ok(Pays::Network {
            account,
            reference,
            hash,
        })
    }

    /// The payment that a request asks for.
    pub(crate) async fn asked_plan(
        &self,
        ctx: &mut Context,
        once: &Once,
        party: &str,
        source: Source,
        asked: &Payable,
        amount: Money,
    ) -> Result<Plan, Fault> {
        match &asked.pays {
            Pays::Wallet(wallet) => {
                self.wallet_plan(ctx, once, party, source, wallet, amount)
                    .await
            }
            Pays::Network {
                account,
                reference,
                hash,
            } => {
                let terms = (account.as_str(), reference.as_str(), hash.as_str());
                self.network_plan(ctx, once, party, source, terms, amount)
                    .await
            }
        }
    }

    /// `instant_out` to the account that the network named, with its reference (TRF-066).
    async fn network_plan(
        &self,
        ctx: &mut Context,
        once: &Once,
        party: &str,
        source: Source,
        (stored, reference, hash): (&str, &str, &str),
        amount: Money,
    ) -> Result<Plan, Fault> {
        if source.end.kind != "wallet" {
            return Err(invalid("source"));
        }
        let account = self.outside.external_account(stored).await?;
        let account = account.ok_or(TransferError::PayeeNotUsable)?;
        let bank = account.bank_code.clone();
        let found = Found::Account {
            account,
            alias: false,
        };
        // Another part may answer with another account than the request named.
        if hex_of(self.value_hash(&found.describe()?)) != hash {
            return Err(Fault::Damaged("account"));
        }
        let target = self.payee_of(ctx, party, once, found, false).await?;
        if !target.payee.usable() {
            return Err(TransferError::PayeeNotUsable.into());
        }
        let route = Some(TransferRoute::Instant);
        let (movement_type, _) = self.to_bank(ctx, party, &bank, amount, route).await?;
        if movement_type != "instant_out" {
            return Err(invalid("amount"));
        }
        let looked_up = self.looked_up(&target).await?;
        let destination = target.payee.external_ref.clone();
        let check = self.check_without_name(ctx, party, once, &target).await?;
        self.complete(party, (movement_type, amount), &check)
            .await?;
        Ok(Plan {
            ask: QuoteAsk {
                counter: None,
                own: false,
                movement_type: movement_type.to_owned(),
                source: source.end,
                destination: Endpoint {
                    kind: "bank_account".to_owned(),
                    reference: destination.ok_or(Fault::Damaged("payee"))?,
                },
                amount,
                network_reference: Some(reference.to_owned()),
            },
            received: amount.currency(),
            payee: Some(target.payee.id.clone()),
            check: Some(check),
            next_batch: None,
            claim: None,
            remit: None,
            looked_up,
        })
    }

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
        let found = Found::Account {
            account: asked.account.clone(),
            alias: false,
        };
        let value_hash = hex_of(self.value_hash(&found.describe()?));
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
            "value_hash": value_hash,
        })
        .to_string();
        let (row, day) = (row.as_str(), i64::from(rules.requests_per_day));
        let (id, payer, amount) = (id.as_str(), payer.as_str(), asked.amount);
        self.boundaries.step_boundary(Boundary::new(
            "transfer.NetworkRequest",
            "keep_network_request",
            Moment::BeforeChange,
        ));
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

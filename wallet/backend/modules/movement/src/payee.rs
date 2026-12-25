// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Where money goes that leaves the wallets: which port names the account of a type, whether
//! its answer fits the type, and the discount that a quote has fixed.

use kit_db::{Context, RowId, Tx};
use kit_ids::{OutsideAccountId, PartyId};
use kit_money::{Money, Ppm};

use crate::MovementEndpoint;
use crate::engine::{Fault, row};
use crate::queries::{Discount, PutDiscount};
use crate::stored::Stored;
use crate::{Engine, MovementEndpointKind, MovementError, Payee};

/// The kind of the endpoint of a type whose destination is a saved account outside.
pub(crate) fn outside_kind(movement_type: &str) -> Option<MovementEndpointKind> {
    match movement_type {
        "bank_transfer_out" | "instant_out" => Some(MovementEndpointKind::ExternalAccount),
        "claim_transfer" => Some(MovementEndpointKind::Alias),
        "bill_payment" | "airtime_purchase" | "prepaid_purchase" => {
            Some(MovementEndpointKind::Biller)
        }
        _ => None,
    }
}

/// Whether a value has the form of a telephone number (proofs.md §2.1).
pub(crate) fn is_phone(account: &str) -> bool {
    let digits = account.strip_prefix('+');
    digits.is_some_and(|digits| {
        (7..=15).contains(&digits.len()) && digits.bytes().all(|byte| byte.is_ascii_digit())
    })
}

/// The `type` of the row `to_account` for an act (proofs.md §2.1).
pub(crate) fn account_type(act: &str) -> &'static str {
    if act == "payment_airtime" {
        "phone"
    } else {
        "account"
    }
}

/// The account outside that an endpoint names.
pub(crate) fn outside_of(movement_type: &str, endpoint: &MovementEndpoint) -> Result<RowId, Fault> {
    let other = endpoint.account_id.is_some() || endpoint.account_code.is_some();
    if outside_kind(movement_type) != Some(endpoint.kind) || other {
        return Err(Fault::invalid("destination"));
    }
    let reference = endpoint.reference.as_ref();
    let reference = reference.ok_or(Fault::invalid("destination"))?.to_string();
    let account = OutsideAccountId::parse(&reference);
    Ok(row(account
        .map_err(|_| Fault::invalid("destination"))?
        .to_bytes()))
}

impl Engine {
    /// The saved account of this person for this type, only in the form of the type: airtime
    /// goes to a telephone number, a bill to the number of a customer at a biller.
    pub(crate) async fn payee_of(
        &self,
        tx: &mut Tx<'_>,
        movement_type: &str,
        party: PartyId,
        account: OutsideAccountId,
    ) -> Result<Option<Payee>, Fault> {
        let outbound = self.outbound.as_ref();
        let outbound = outbound.ok_or(MovementError::TypeNotAvailable)?;
        let found = match outside_kind(movement_type) {
            Some(MovementEndpointKind::Biller) => {
                outbound.payees.biller_account(tx, party, account).await?
            }
            Some(_) => outbound.payees.payee(tx, party, account).await?,
            None => None,
        };
        Ok(found.filter(|payee| match movement_type {
            "airtime_purchase" | "claim_transfer" => is_phone(&payee.account),
            "bill_payment" | "prepaid_purchase" => {
                payee.account.contains(' ') && !is_phone(&payee.account)
            }
            _ => true,
        }))
    }

    /// The discount of a new quote; only airtime has one, and it must be agreed.
    pub(crate) fn discount_for(
        &self,
        movement_type: &str,
        amount: Money,
    ) -> Result<Option<Money>, Fault> {
        if movement_type != "airtime_purchase" {
            return Ok(None);
        }
        let agreed = self
            .parts
            .configuration
            .discount(movement_type, amount.currency());
        let agreed = agreed.filter(|share| share.parts() < Ppm::WHOLE.parts());
        let agreed = agreed.ok_or(MovementError::TypeNotAvailable)?;
        Ok(Some(amount.percentage(agreed)?))
    }

    pub(crate) async fn keep_discount(
        tx: &mut Tx<'_>,
        quote: RowId,
        discount: Money,
    ) -> Result<(), Fault> {
        tx.optional::<PutDiscount>((quote, discount.minor_units()))
            .await?;
        Ok(())
    }

    /// The discount that the quote of a movement has fixed, if it has one.
    pub(crate) async fn discount_of(
        &self,
        ctx: &mut Context,
        stored: &Stored,
    ) -> Result<Option<Money>, Fault> {
        let quote = stored.movement.quote_id.ok_or(Fault::Damaged("quote"))?;
        let asked = (row(quote.to_bytes()),);
        let found = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<Discount>(asked)))
            .await?;
        let currency = stored.movement.amount.currency();
        Ok(found.map(|(units,)| Money::new(currency, units)))
    }
}

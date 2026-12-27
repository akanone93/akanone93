// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a quote refuses: parts that are not built, and the terms of a claim.

use kit_ids::WalletId;
use kit_money::Money;
use pricing_limits::{GiveBack, Price};

use crate::engine::{CLAIM, Fault};
use crate::{Engine, MovementError, QuoteRequest};

/// What is not built is refused and never ignored.
pub(crate) fn plain(request: &QuoteRequest, service: bool) -> Result<(), Fault> {
    let extra = !request.parts.is_empty()
        || (request.structured_reference.is_some()
            && request.movement_type.as_str() != crate::debit::NETWORK_DEBIT)
        || request.second_person.as_ref().is_some_and(|second| {
            // A company rule is decided by business, and more than one person is not built.
            second.approvers != 1 || second.set_by.as_str() == "business"
        })
        || request.service_step != service
        // Only a refund names another movement.
        || (request.movement_type.as_str() != crate::shop::REFUND
            && (request.parent_id.is_some() || request.relation.is_some()));
    if extra {
        return Err(MovementError::TypeNotAvailable.into());
    }
    Ok(())
}

pub(crate) fn insufficient(source: WalletId, available: Money) -> Fault {
    let account = kit_ids::LedgerAccountId::from_bytes(source.to_bytes());
    match account {
        Ok(account_id) => Fault::Wallet(wallets::Fault::Ledger(ledger::Fault::Refused(
            ledger::LedgerError::InsufficientFunds {
                account_id,
                available,
            },
        ))),
        Err(_) => Fault::Damaged("account"),
    }
}

const DAY: i64 = 86_400_000;

impl Engine {
    /// The lifetime of the claim of a quote and whether the charges come back without one.
    pub(crate) fn claim_terms(
        &self,
        name: &str,
        amount: Money,
        price: &Price,
    ) -> Result<Option<(i64, bool)>, Fault> {
        if name != CLAIM {
            return Ok(None);
        }
        // The claimant gets the whole amount.
        if price.receiver_gets != amount {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let lifetime = self
            .parts
            .configuration
            .claim_lifetime(amount.currency())
            .filter(|ms| (DAY..=30 * DAY).contains(ms))
            .ok_or(MovementError::TypeNotAvailable)?;
        Ok(Some((lifetime, price.give_back != GiveBack::None)))
    }
}

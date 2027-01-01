// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a movement books: the lines of its definition with its amounts, and who approved it.

use crate::MovementError;
use crate::definitions::{Amount, Definition, Party, definition_at};
use crate::engine::Fault;
use crate::quote::code;
use crate::stored::{Stored, hash_of, wallet as wallet_id};
use crate::taxes::tax_lines;
use kit_contract::EntityRef;
use kit_contract::KeptApproval;
use kit_money::Money;
use wallets::provider::{ProviderAccount, ProviderApprover, ProviderLine, ProviderPlace};

/// The lines of the journal of a definition with the amounts of this movement.
pub(crate) fn lines(
    definition: &Definition,
    stored: &Stored,
    discount: Option<Money>,
) -> Result<Vec<ProviderLine>, Fault> {
    let movement = &stored.movement;
    let total = movement.total.ok_or(Fault::Damaged("total"))?;
    let mut lines = Vec::new();
    for posting in definition.postings {
        let amount = match posting.amount {
            Amount::Amount => movement.amount,
            Amount::Received => movement.received,
            Amount::Total => total,
            Amount::Fee => stored.fee,
            Amount::Tax => {
                lines.extend(tax_lines(&stored.taxes, stored.tax, posting.side)?);
                continue;
            }
            // No type that is started has one.
            Amount::Sum(_) => return Err(invalid()),
            Amount::Discount => discount.ok_or_else(invalid)?,
            Amount::AmountLessDiscount => {
                movement.amount.checked_sub(discount.ok_or_else(invalid)?)?
            }
            Amount::Margin => stored.margin().ok_or_else(invalid)?,
            Amount::AmountLessMargin => movement
                .amount
                .checked_sub(stored.margin().ok_or_else(invalid)?)?,
        };
        if amount.minor_units() == 0 {
            continue;
        }
        // The unsettled account of a merchant stands for its wallet where that one counts.
        let unsettled = stored.shop.as_ref().filter(|shop| {
            posting.account == "2200"
                && movement.movement_type.as_str() != crate::shop::REFUND
                && shop.account == crate::shop::MerchantAccount::Unsettled
        });
        let place = match (posting.party, posting.account) {
            (Party::Source | Party::Destination, _) if unsettled.is_some() => {
                let merchant = unsettled.ok_or_else(invalid)?.merchant;
                let owner = EntityRef::parse(&merchant.to_string()).map_err(|_| invalid())?;
                ProviderPlace::Account(ProviderAccount {
                    account_code: code("2210")?,
                    owner_ref: Some(owner),
                })
            }
            (Party::Source, _) => ProviderPlace::Wallet(stored.source),
            (Party::Destination, _) => ProviderPlace::Wallet(wallet_id(stored.destination)?),
            (
                Party::Institution,
                account @ ("1110" | "1400" | "4000" | "4100" | "2050" | "2400" | "2410" | "2420"),
            ) => ProviderPlace::Account(ProviderAccount {
                account_code: code(account)?,
                owner_ref: None,
            }),
            (Party::Institution, _) => return Err(invalid()),
        };
        lines.push(ProviderLine {
            place,
            side: posting.side,
            amount,
        });
    }
    Ok(lines)
}

pub(crate) fn definition_of(stored: &Stored) -> Result<&'static Definition, Fault> {
    definition_at(
        stored.movement.movement_type.as_str(),
        stored.movement.definition_version,
    )
    .ok_or_else(|| MovementError::TypeNotAvailable.into())
}

/// The payer, or everybody whose confirmation the movement keeps (wallets.md §4.1).
pub(crate) fn approvers(
    stored: &Stored,
    kept: &[KeptApproval],
) -> Result<Vec<ProviderApprover>, Fault> {
    let payer = [(stored.party, stored.approval_hash)];
    let all: Vec<_> = if kept.is_empty() {
        payer.to_vec()
    } else {
        kept.iter().map(|one| (one.party, one.content)).collect()
    };
    all.into_iter()
        .map(|(party_id, hash)| {
            Ok(ProviderApprover {
                party_id,
                evidence_hash: hash_of(hash)?,
            })
        })
        .collect()
}

pub(crate) fn invalid() -> Fault {
    MovementError::DefinitionInvalid {
        amounts: Vec::new(),
    }
    .into()
}

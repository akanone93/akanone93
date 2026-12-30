// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Mandates whose payee is a saved account outside: a payee charges a wallet through a network
//! (`network_debit`, PMT-081), or a schedule sends money to it (TRF-040).

use kit_db::{RowId, Tx};
use kit_ids::{OutsideAccountId, PartyId, WalletId};

use crate::content::is_name;
use crate::engine::{Fault, row, wallet_of};
use crate::payee::outside_of;
use crate::queries::{DebitPaid, DebitUsed, PutMandatePayee, PutQuoteDebit};
use crate::stored::Stored;
use crate::{Engine, MovementEndpoint, MovementEndpointKind, MovementError, QuoteRequest};

/// A debit that a payee takes through a network.
pub(crate) const NETWORK_DEBIT: &str = "network_debit";

/// Whether a mandate of this module for a payee outside carries movements of this type, and
/// nothing else does (MOV-053). The database holds the same rule. `business` has no mandates: it
/// sends the items that a company has confirmed (MOV-080).
pub(crate) fn carries_out(owner: &str, movement_type: &str) -> bool {
    match owner {
        "business" => matches!(movement_type, "bank_transfer_out" | "instant_out"),
        "payments" => movement_type == NETWORK_DEBIT,
        "transfers" => matches!(movement_type, "bank_transfer_out" | "instant_out"),
        _ => false,
    }
}

/// Who the payer confirms as the receiver of a mandate.
pub(crate) struct Receiving {
    pub(crate) destination: RowId,
    pub(crate) party: PartyId,
    pub(crate) number: String,
    pub(crate) name: String,
    /// Whether the receiver is an account outside.
    pub(crate) outside: bool,
}

/// The receiver that an execution names, in the form of its type.
pub(crate) fn destination_of(
    movement_type: &str,
    endpoint: &MovementEndpoint,
) -> Result<RowId, Fault> {
    if matches!(
        movement_type,
        NETWORK_DEBIT | "bank_transfer_out" | "instant_out"
    ) {
        outside_of(movement_type, endpoint)
    } else {
        Ok(row(wallet_of(endpoint, "destination")?.to_bytes()))
    }
}

impl Engine {
    /// The receiver of the terms: a wallet, or for the modules that send money outside a saved
    /// account outside of the payer.
    pub(crate) async fn receiving_of(
        &self,
        tx: &mut Tx<'_>,
        owner: &str,
        party: PartyId,
        endpoint: &MovementEndpoint,
    ) -> Result<Receiving, Fault> {
        let unusable = || Fault::from(MovementError::DestinationNotUsable);
        if endpoint.kind != MovementEndpointKind::ExternalAccount {
            let wallet = wallet_of(endpoint, "destination")?;
            let found = self.parts.directory.wallet(tx, wallet).await?;
            let found = found.filter(|facts| is_name(&facts.name));
            let found = found.ok_or_else(unusable)?;
            return Ok(Receiving {
                destination: row(wallet.to_bytes()),
                party: found.owner,
                number: found.number,
                name: found.name,
                outside: false,
            });
        }
        if !matches!(owner, "payments" | "transfers") {
            return Err(unusable());
        }
        let destination = outside_of(NETWORK_DEBIT, endpoint)?;
        let account = OutsideAccountId::from_bytes(*destination.as_bytes());
        let account = account.map_err(|_| Fault::invalid("destination"))?;
        let found = self.payee_of(tx, NETWORK_DEBIT, party, account).await?;
        let found = found.filter(|payee| is_name(&payee.name));
        let found = found.ok_or_else(unusable)?;
        Ok(Receiving {
            destination,
            party,
            number: found.account,
            name: found.name,
            outside: true,
        })
    }

    /// The number and the name of the receiver of a mandate; nothing where nobody knows it any
    /// more.
    pub(crate) async fn payee_shown(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        destination: RowId,
    ) -> Result<Option<(String, String)>, Fault> {
        let wallet = WalletId::from_bytes(*destination.as_bytes());
        let wallet = wallet.map_err(|_| Fault::Damaged("mandate"))?;
        if let Some(found) = self.parts.directory.wallet(tx, wallet).await? {
            return Ok(Some((found.number, found.name)));
        }
        let account = OutsideAccountId::from_bytes(*destination.as_bytes());
        let account = account.map_err(|_| Fault::Damaged("mandate"))?;
        if self.outbound.is_none() {
            return Ok(None);
        }
        let found = self.payee_of(tx, NETWORK_DEBIT, party, account).await?;
        Ok(found.map(|payee| (payee.account, payee.name)))
    }

    /// Marks a new mandate as one of a payee outside.
    pub(crate) async fn keep_payee(tx: &mut Tx<'_>, mandate: RowId) -> Result<(), Fault> {
        tx.optional::<PutMandatePayee>((mandate,)).await?;
        Ok(())
    }

    /// Refuses a debit that another movement has paid since the quote. Of two at the same moment
    /// the key of the table stops the second, which ends here when it is carried on.
    pub(crate) async fn unpaid(tx: &mut Tx<'_>, stored: &Stored) -> Result<(), Fault> {
        let movement = &stored.movement;
        if movement.movement_type.as_str() != NETWORK_DEBIT {
            return Ok(());
        }
        let quote = movement.quote_id.ok_or(Fault::Damaged("quote"))?;
        match tx.optional::<DebitPaid>((row(quote.to_bytes()),)).await? {
            Some(_) => Err(MovementError::MandateNotValid.into()),
            None => Ok(()),
        }
    }

    /// Ties the debit of the network to its quote; a debit that already paid is refused.
    pub(crate) async fn name_debit(
        tx: &mut Tx<'_>,
        quote: RowId,
        request: &QuoteRequest,
    ) -> Result<(), Fault> {
        if request.movement_type.as_str() != NETWORK_DEBIT {
            return Ok(());
        }
        let reference = request.structured_reference.as_ref();
        let reference = reference.ok_or(Fault::invalid("structured_reference"))?;
        let reference = reference.as_str();
        if tx.optional::<DebitUsed>((reference,)).await?.is_some() {
            return Err(MovementError::MandateNotValid.into());
        }
        tx.optional::<PutQuoteDebit>((quote, reference)).await?;
        Ok(())
    }
}

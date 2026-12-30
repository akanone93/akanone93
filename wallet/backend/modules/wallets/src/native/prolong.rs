// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Prolonging a hold of a wallet, for the module that has placed it (LED-036).

use kit_contract::Admitted;
use kit_db::Tx;
use kit_errors::GeneralError;
use kit_ids::{HoldId, Instant};
use ledger::{ExtendHoldRequest, Intent, LedgerHoldExtension, ModuleName};

use super::NativeProvider;
use crate::Fault;
use crate::provider::op;

impl NativeProvider {
    /// Moves the end of a hold to a later time, in the transaction of the caller. The ledger
    /// answers the hold of another module as one that does not exist. A repeat for the same
    /// end has no second effect.
    ///
    /// # Errors
    /// `NotAllowed` for who is no module, `NotFound` for a hold of no wallet, and the
    /// refusals of the ledger.
    pub async fn prolong_hold(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PlaceHold>,
        hold: HoldId,
        until: Instant,
    ) -> Result<(), Fault> {
        let refused = || Fault::General(GeneralError::NotAllowed);
        let module = admitted.principal().calling_module().ok_or_else(refused)?;
        self.wallets.wallet_of(tx, hold).await?;
        // A code takes no long run of digits, so the instant stands in parts.
        let ms = until.unix_millis();
        let key = format!(
            "prolong:{hold}:{}:{}:{}",
            ms / 100_000_000,
            ms / 10_000 % 10_000,
            ms % 10_000
        );
        let intent = Intent {
            module: ModuleName::parse(module.name()).map_err(|_| refused())?,
            key: kit_contract::Code::parse(&key).map_err(|_| refused())?,
        };
        let request = ExtendHoldRequest {
            extension: LedgerHoldExtension {
                hold_id: hold,
                expires_at: until,
            },
        };
        let ledger = &self.wallets.ledger;
        ledger.extend_hold(tx, &intent, &request).await?;
        Ok(())
    }
}

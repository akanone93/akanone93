// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The reason with which the first refusal ends a movement (MOV-013).

use pricing_limits::PricingFault;

use crate::MovementError;
use crate::engine::Fault;

pub(crate) fn registered(error: &impl kit_contract::registry::ModuleError) -> String {
    kit_contract::registry::code(error).to_string()
}

/// The code of a refusal; nothing for a failure, after which the movement stays `received`.
pub(crate) fn reason(fault: &Fault) -> Option<String> {
    use wallets::Fault as Wallet;
    match fault {
        Fault::Refused(error) => Some(registered(error)),
        Fault::CutOff(error) => Some(registered(error)),
        Fault::Ended(code) => Some(code.to_string()),
        Fault::Wallet(Wallet::Refused(error)) => Some(registered(error)),
        Fault::Wallet(Wallet::Ledger(ledger::Fault::Refused(error))) => Some(registered(error)),
        Fault::Wallet(Wallet::General(kit_errors::GeneralError::NotFound)) => {
            Some(registered(&MovementError::DestinationNotUsable))
        }
        Fault::Pricing(PricingFault::Refused(error)) => Some(registered(error)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests may stop")]

    use super::{reason, registered};
    use crate::MovementError;
    use crate::engine::Fault;
    use kit_errors::GeneralError;

    // Verifies: MOV-013.
    #[test]
    fn a_refusal_ends_with_its_own_reason_and_a_failure_ends_nothing() {
        let refusals = [
            MovementError::TypeNotAvailable,
            MovementError::DestinationNotUsable,
            MovementError::SourceNotUsable,
            MovementError::ApprovalInvalid,
            MovementError::MandateNotValid,
        ];
        let mut seen = std::collections::BTreeSet::new();
        for refusal in refusals {
            let code = registered(&refusal);
            assert_eq!(reason(&Fault::from(refusal)), Some(code.clone()));
            assert!(code.starts_with("WLT-11"), "{code}");
            assert!(seen.insert(code));
        }
        let owner = wallets::Fault::General(GeneralError::NotFound);
        let unusable = registered(&MovementError::DestinationNotUsable);
        assert_eq!(reason(&Fault::Wallet(owner)), Some(unusable));
        // The movement stays open: what failed says nothing about it.
        for failure in [
            Fault::Stopped,
            Fault::EndsUnknown,
            Fault::Damaged("price"),
            Fault::General(GeneralError::NotFound),
        ] {
            assert_eq!(reason(&failure), None, "{failure:?}");
        }
    }
}

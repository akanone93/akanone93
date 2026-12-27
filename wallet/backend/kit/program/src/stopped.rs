// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a person under an own emergency stop can still ask for at the door (trust.md §4.1 and
//! §4.3, `TRS-012`, `TRS-050`). What moves money or changes something is refused; reading
//! stays open, and the changes of this table only. Only the reason `own_stop` opens this: under
//! any other or an unknown reason nothing of it is open (W-0026 point 2, `IDN-124/a`).

use kit_contract::Effect;

/// The changes that stay open, each with its reason. A change that is not here is refused.
const OPEN: [(&str, &str); 16] = [
    // Seeing the stop: the session of the person lives on.
    ("identity.RenewToken", "see the stop"),
    ("identity.UnlockSession", "see the stop"),
    ("identity.SignOut", "only ends"),
    ("message.MarkRead", "messages go on"),
    // Keeping, setting again and lifting with the own evidence; risk and watch check it.
    ("trust.SetEmergencyStop", "only stops"),
    ("trust.KeepStop", "keeps or undoes the stop"),
    ("trust.LiftEmergencyStop", "lift with evidence"),
    ("identity.PrepareApproval", "evidence of the lift"),
    ("identity.VerifyApproval", "evidence of the lift"),
    ("risk.SetProtection", "step and lift of the stop"),
    // Reporting.
    ("trust.ReportFraud", "report"),
    ("trust.AddToReport", "report"),
    ("support.OpenDispute", "report"),
    // The steps of the stop itself, which only stop.
    ("identity.EndSession", "only ends"),
    ("card.Freeze", "only stops"),
    ("movement.Cancel", "only stops"),
];

/// Whether an own stop of the person leaves this operation open.
pub(crate) fn open_while_stopped(name: &str, effect: Effect) -> bool {
    effect == Effect::Reads || OPEN.iter().any(|(open, _)| *open == name)
}

#[cfg(test)]
mod tests {
    use kit_contract::Module;

    use super::*;

    // Verifies: TRS-012, TRS-050.
    #[test]
    fn every_line_names_an_operation_and_stays_open() {
        for (name, _) in OPEN {
            let exists = |module: &Module| module.purposes().contains(&name);
            assert!(Module::ALL.iter().any(exists), "{name}");
            assert!(open_while_stopped(name, Effect::Acts), "{name}");
        }
    }

    // Verifies: TRS-012.
    #[test]
    fn what_moves_or_changes_is_refused_and_reading_is_not() {
        for name in [
            "movement.Submit",
            "movement.Quote",
            "movement.DecideApproval",
            "identity.AnswerApproval",
            "identity.RemoveDevice",
            "identity.ChangePhone",
            "card.Unfreeze",
            "trust.EndStopCode",
            "trust.RemoveTrustedPerson",
            "trust.WithdrawReport",
            "not.AnOperation",
        ] {
            assert!(!open_while_stopped(name, Effect::Writes), "{name}");
            assert!(!open_while_stopped(name, Effect::Acts), "{name}");
        }
        assert!(open_while_stopped("movement.Get", Effect::Reads));
    }
}

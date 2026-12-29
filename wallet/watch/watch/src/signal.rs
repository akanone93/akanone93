// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The codes of signals that a record may carry, with their severity (security §5). The watch
//! holds its own list: it shares no code with the parts, and a test compares it with the
//! document.

/// Code and OCSF severity: 2 low, 3 medium, 4 high, 5 highest.
pub(crate) const SIGNALS: [(&str, u8); 40] = [
    ("call_refused", 3),
    ("call_replayed", 4),
    ("part_refused", 5),
    ("token_misused", 4),
    ("content_differs", 4),
    ("confirmation_reused", 4),
    ("pin_locked_many", 5),
    ("signin_refused_burst", 4),
    ("code_guessing", 4),
    ("foreign_object_access", 4),
    ("cell_mismatch", 5),
    ("rate_limit_burst", 3),
    ("staff_signature_failed", 4),
    ("staff_reveal_limit", 4),
    ("staff_own_party", 3),
    ("mass_export", 4),
    ("exclusive_rights_attempt", 4),
    ("change_objected", 4),
    ("emergency_access_started", 4),
    ("state_differs", 5),
    ("ability_refused", 5),
    ("database_refused", 5),
    ("key_refused", 5),
    ("development_key_refused", 4),
    ("rules_signature_invalid", 5),
    ("file_refused", 3),
    ("callback_refused", 3),
    ("connection_refused", 5),
    ("unknown_service", 4),
    ("image_refused", 5),
    ("secret_found", 5),
    ("personal_data_in_log", 4),
    ("clock_difference", 4),
    ("copy_failed", 4),
    ("copy_change_attempt", 5),
    ("page_policy_violation", 3),
    ("app_differs", 5),
    ("name_imitated", 3),
    // Findings of watch §15 that a part reports as a signal and security §5 does not list.
    ("foreign_release", 5),
    ("forbidden_ability", 5),
];

/// The severity of a code; nothing for a code that is not listed.
pub(crate) fn severity(code: &str) -> Option<u8> {
    SIGNALS.iter().find(|one| one.0 == code).map(|one| one.1)
}

#[cfg(test)]
mod tests {
    use super::SIGNALS;

    const DOCUMENT: &str = include_str!("../../../docs/security.md");

    // Verifies: SCR-120.
    #[test]
    fn the_list_is_that_of_the_document() {
        let section = DOCUMENT.split("\n## 5. Security signals").nth(1);
        let section = section.and_then(|s| s.split("\n## 6.").next());
        let rows: Vec<(&str, u8)> = section
            .into_iter()
            .flat_map(str::lines)
            .filter_map(|line| {
                let mut cells = line.split('|').map(str::trim).skip(1);
                let code = cells.next()?.strip_prefix('`')?.strip_suffix('`')?;
                let severity = match cells.nth(1)? {
                    "low" => 2,
                    "medium" => 3,
                    "high" => 4,
                    "highest" => 5,
                    _ => return None,
                };
                Some((code, severity))
            })
            .collect();
        assert_eq!(SIGNALS.get(..38), Some(rows.as_slice()));
    }
}

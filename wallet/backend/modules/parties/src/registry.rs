// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The fields that are registered for each module and purpose (parties.md §15). What is not
//! here is not returned to anybody who is a module (PTY-040).

use kit_contract::Module;

/// Every field that a caller can ask for.
pub(crate) const ALL: &[&str] = &[
    "kind",
    "state",
    "level",
    "language",
    "segment",
    "residence_country",
    "date_of_birth",
    "gender",
    "findable",
    "name_display",
    "names",
    "phone",
    "email",
    "address",
    "identity_number",
    "legal_name",
    "registration_number",
    "activity_code",
    "beneficial_owners",
    "documents",
];

/// How a registered field is given.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Shown {
    Full,
    Masked,
}

struct Entry {
    fields: &'static [&'static str],
    purposes: &'static [&'static str],
    masked: &'static [&'static str],
    /// Fields that are given only about an organisation.
    organisation: &'static [&'static str],
}

const fn entry(fields: &'static [&'static str], purposes: &'static [&'static str]) -> Entry {
    Entry {
        fields,
        purposes,
        masked: &[],
        organisation: &[],
    }
}

fn of(module: Module) -> Option<Entry> {
    Some(match module {
        Module::Identity => entry(
            &[
                "phone",
                "email",
                "language",
                "name_display",
                "date_of_birth",
            ],
            &["sign_in", "recovery"],
        ),
        Module::Onboarding => entry(ALL, &["identity_check"]),
        Module::Consent => entry(
            &["name_display", "date_of_birth"],
            &["privacy_request", "guardian_consent"],
        ),
        Module::Messages => entry(
            &["phone", "email", "language", "name_display"],
            &["delivery"],
        ),
        Module::Risk => entry(
            &[
                "name_display",
                "names",
                "date_of_birth",
                "residence_country",
                "identity_number",
                "address",
                "beneficial_owners",
            ],
            &["screening", "case"],
        ),
        _ => return of_money(module),
    })
}

/// The entries of the modules that hold money or serve customers.
fn of_money(module: Module) -> Option<Entry> {
    Some(match module {
        Module::Accounts => entry(&["name_display", "address", "language"], &["statement"]),
        Module::Transfers | Module::Payments => Entry {
            masked: &["name_display"],
            ..entry(&["name_display"], &["payee_confirmation", "own_records"])
        },
        Module::Cards => entry(&["name_display", "address", "phone"], &["card_issue"]),
        Module::Lending => entry(
            &[
                "names",
                "date_of_birth",
                "identity_number",
                "address",
                "phone",
                "segment",
            ],
            &["credit_application"],
        ),
        Module::Agents | Module::Merchants | Module::Business => Entry {
            masked: &["name_display"],
            organisation: &[
                "legal_name",
                "registration_number",
                "activity_code",
                "address",
            ],
            ..entry(
                &[
                    "name_display",
                    "legal_name",
                    "registration_number",
                    "activity_code",
                    "address",
                ],
                &["counterparty", "agreement", "own_records"],
            )
        },
        Module::Savings | Module::Marketplace | Module::Insights => Entry {
            masked: &["name_display"],
            ..entry(
                &["name_display", "language", "segment"],
                &["membership", "offer", "own_records"],
            )
        },
        Module::Support => Entry {
            masked: &["name_display", "email"],
            ..entry(
                &["name_display", "email", "phone"],
                &["support_case", "own_records"],
            )
        },
        _ => return None,
    })
}

/// How the module gets the field for the purpose, or `None` when it is not registered.
pub(crate) fn shown(
    module: Module,
    purpose: &str,
    field: &str,
    organisation: bool,
) -> Option<Shown> {
    let entry = of(module)?;
    let only_organisation = entry.organisation.contains(&field) && !organisation;
    if !entry.purposes.contains(&purpose) || !entry.fields.contains(&field) || only_organisation {
        return None;
    }
    Some(if entry.masked.contains(&field) {
        Shown::Masked
    } else {
        Shown::Full
    })
}

/// Whether the module may store or read its own outside accounts, or private texts, with
/// this purpose (PTY-103, §15).
pub(crate) fn private(module: Module, purpose: &str, account: bool) -> bool {
    let stores = match module {
        Module::Transfers
        | Module::Payments
        | Module::Agents
        | Module::Merchants
        | Module::Business => true,
        Module::Savings | Module::Marketplace | Module::Insights | Module::Support => !account,
        _ => false,
    };
    stores && of(module).is_some_and(|entry| entry.purposes.contains(&purpose))
}

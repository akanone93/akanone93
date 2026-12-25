// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The applied migrations beside those the program was built with (`ARC-042`, `ARC-020`).

use aws_lc_rs::digest::{SHA256, digest};
use kit_db::{Context, DbError, Migration, Owner};

/// The function through which a program sees what is applied.
pub const APPLIED_MIGRATION: Migration = Migration::new(
    9,
    "0009_applied",
    include_str!("../migrations/0009_applied.sql"),
);

/// Every migration of the source tree: number, name, content.
const BUILT: &[(i32, &str, &str)] = include!(concat!(env!("OUT_DIR"), "/migrations.rs"));

/// The first number that belongs to a module.
const FIRST_OF_MODULES: i32 = 10;

kit_db::shared_queries! {
    list = applied_checks;
    /// What is applied to this database.
    read Applied = "queries/applied.sql": () -> (i32, String, Vec<u8>);
}

/// What differs, for the module with this name: an applied file that the program was not
/// built with or that differs, and a file of the kit or of the module that is not applied.
fn differences(applied: &[(i32, String, Vec<u8>)], module: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    for (number, name, hash) in applied {
        let known = BUILT.iter().any(|(built, file, sql)| {
            built == number
                && file == name
                && digest(&SHA256, sql.as_bytes()).as_ref() == hash.as_slice()
        });
        if !known {
            wrong.push(format!("{number} is unknown here or differs"));
        }
    }
    for (number, name, _) in BUILT {
        let own = name.split_once('_').is_some_and(|(_, rest)| {
            let after = rest.strip_prefix(module);
            after.is_some_and(|after| after.is_empty() || after.starts_with('_'))
        });
        let needed = *number < FIRST_OF_MODULES || own;
        if needed && !applied.iter().any(|(found, _, _)| found == number) {
            wrong.push(format!("{number} is not applied"));
        }
    }
    wrong
}

/// Asks the database with the reading role of the module, and compares.
///
/// # Errors
/// What the database says.
pub(crate) async fn compare<M: Owner>(
    context: &mut Context,
    _: M,
    name: &str,
) -> Result<Vec<String>, DbError> {
    let applied = context
        .read_boxed(|rx| Box::pin(async move { rx.all::<Applied<M>>(()).await }))
        .await?;
    Ok(differences(&applied, name))
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn all() -> Vec<(i32, String, Vec<u8>)> {
        let of = |(n, name, sql): &(i32, &str, &str)| {
            let hash = digest(&SHA256, sql.as_bytes()).as_ref().to_vec();
            (*n, (*name).to_owned(), hash)
        };
        BUILT.iter().map(of).collect()
    }

    // Verifies: ARC-042, ARC-020.
    #[test]
    fn a_missing_an_altered_and_an_unknown_file_are_named() {
        assert_eq!(differences(&all(), "messages"), [""; 0]);
        let without: Vec<_> = all().into_iter().filter(|row| row.0 != 121).collect();
        assert_eq!(differences(&without, "messages"), ["121 is not applied"]);
        assert_eq!(differences(&without, "reporting"), [""; 0]);
        let mut altered = all();
        altered.first_mut().expect("a migration").2 = vec![0; 32];
        assert_eq!(
            differences(&altered, "messages"),
            ["1 is unknown here or differs"]
        );
        let mut newer = all();
        newer.push((999, "0999_messages_later".to_owned(), vec![0; 32]));
        assert_eq!(
            differences(&newer, "messages"),
            ["999 is unknown here or differs"]
        );
    }
}

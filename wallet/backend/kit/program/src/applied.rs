// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The applied migrations beside those the program was built with (`ARC-042`, `ARC-020`).

use kit_db::{Context, DbError, Migration, Owner};

use crate::part::hex;

/// The function through which a program sees what is applied.
pub const APPLIED_MIGRATION: Migration = Migration::new(
    9,
    "0009_applied",
    include_str!("../migrations/0009_applied.sql"),
);

/// Every migration of the source tree, one in each line: number, name, SHA-256 of the content.
const BUILT: &str = include_str!(concat!(env!("OUT_DIR"), "/migrations.txt"));

/// One migration of the source tree: number, name, SHA-256 of the content.
type Built = (i32, &'static str, Vec<u8>);

/// Nothing if the list is empty or one line of it cannot be read: a line that was left out
/// would be a migration that nobody misses.
fn built(list: &'static str) -> Option<Vec<Built>> {
    let line = |line: &'static str| {
        let mut words = line.split(' ');
        let number = words.next()?.parse().ok()?;
        let name = words.next()?;
        let hash = hex(words.next()?).filter(|hash| hash.len() == 32)?;
        words.next().is_none().then_some((number, name, hash))
    };
    let all: Option<Vec<Built>> = list.lines().map(line).collect();
    all.filter(|all| !all.is_empty())
}

/// The first number that belongs to a module.
const FIRST_OF_MODULES: i32 = 10;

kit_db::shared_queries! {
    list = applied_checks;
    /// What is applied to this database.
    read Applied = "queries/applied.sql": () -> (i32, String, Vec<u8>);
    /// Whether the database waits for a second copy.
    read Copied = "queries/copied.sql": () -> (bool,);
}

/// Whether this database tells a change as done only when a second server has it on disk
/// (`QLT-030`). Where a replica is set but away, a change waits and nobody is told that it is
/// done; only the settings could let it pass alone.
///
/// # Errors
/// Those of the connection.
pub async fn copied<M: Owner>(ctx: &mut Context, _: M) -> Result<bool, DbError> {
    let found = ctx
        .read_boxed(|rx| Box::pin(async move { rx.all::<Copied<M>>(()).await }))
        .await?;
    Ok(matches!(found.as_slice(), [(true,)]))
}

/// What differs, for the module with this name: an applied file that the program was not
/// built with or that differs, and a file of the kit or of the module that is not applied.
fn differences(applied: &[(i32, String, Vec<u8>)], module: &str) -> Vec<String> {
    let Some(all) = built(BUILT) else {
        return vec!["the list of migrations cannot be read".to_owned()];
    };
    let mut wrong = Vec::new();
    for (number, name, hash) in applied {
        let known = all
            .iter()
            .any(|(built, file, sum)| built == number && file == name && sum == hash);
        if !known {
            wrong.push(format!("{number} is unknown here or differs"));
        }
    }
    for (number, name, _) in &all {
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
mod tests {
    use super::*;

    fn all() -> Vec<(i32, String, Vec<u8>)> {
        let of = |(n, name, hash): (i32, &str, Vec<u8>)| (n, name.to_owned(), hash);
        let list = built(BUILT).expect("the list of this build");
        list.into_iter().map(of).collect()
    }

    // Verifies: ARC-042.
    #[test]
    fn a_list_with_a_line_that_cannot_be_read_is_no_list() {
        const SUM: &str = "0000000000000000000000000000000000000000000000000000000000000000";
        assert!(built("").is_none());
        for list in ["x a 00", "1 a", "1 a 00"] {
            assert!(built(list).is_none(), "{list}");
        }
        let one: &'static str = format!("1 a {SUM}").leak();
        assert_eq!(built(one).map(|all| all.len()), Some(1));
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

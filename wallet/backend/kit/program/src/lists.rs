// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The job that fills the copies of a part (`IDN-054`): it takes the lists of each owner in the
//! order of their numbers from the folder into which they are delivered, `identity/1`,
//! `identity/2` and so on. A list that cannot be taken changes nothing and alerts.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use kit_db::{Cause, Context, Owner};
use kit_flow::{Boundary, Moment};
use kit_ids::Random;
use kit_record::{Record, Signal};
use kit_request::{
    Home, LONGEST_LIST, ListFault, ListKeys, ListOwner, check_list, last_list, write_list,
};

use crate::ground::Ground;
use crate::part::context;

/// How often the folder is looked at; an end takes effect within 5 s (`IDN-054`).
const EVERY: Duration = Duration::from_millis(500);

/// Where the lists arrive and who signs them.
pub struct Copies {
    /// The folder with one folder for each owner.
    pub folder: PathBuf,
    /// The installed keys.
    pub keys: ListKeys,
}

/// The number of each owner that has been told of already, so that one fault alerts once.
#[derive(Default)]
pub struct Alerted([i64; 2]);

enum Due {
    Taken,
    Nothing,
}

fn later_waits(folder: &Path, next: i64) -> bool {
    let Ok(found) = std::fs::read_dir(folder) else {
        return false;
    };
    let names = found.filter_map(Result::ok).map(|entry| entry.file_name());
    let mut numbers = names.filter_map(|name| name.to_str()?.parse::<i64>().ok());
    numbers.any(|number| number > next)
}

async fn next_list<M: Owner>(
    ground: &Ground<M>,
    home: Home,
    copies: &Copies,
    owner: ListOwner,
    ctx: &mut Context,
) -> Result<Due, (i64, ListFault)> {
    let last = last_list(ctx, ground.module, owner).await;
    let next = last.map_err(|fault| (0, fault))?.saturating_add(1);
    let folder = copies.folder.join(owner.name());
    let file = folder.join(next.to_string());
    let size = std::fs::metadata(&file).map(|found| found.len());
    let Ok(size) = size else {
        let gap = later_waits(&folder, next);
        return if gap {
            Err((next, ListFault::Number))
        } else {
            Ok(Due::Nothing)
        };
    };
    if usize::try_from(size).map_or(true, |size| size > LONGEST_LIST) {
        return Err((next, ListFault::Form));
    }
    let bytes = std::fs::read(&file).map_err(|_| (next, ListFault::Form))?;
    let checked = check_list(&bytes, owner, home, &copies.keys).map_err(|fault| (next, fault))?;
    if checked.number() != next {
        return Err((next, ListFault::Number));
    }
    let boundary = Boundary::new("program.Lists", "take", Moment::BeforeChange);
    ground.boundaries.step_boundary(boundary);
    let module = ground.module;
    let written = ctx
        .transaction_boxed(Cause::operation("kit.TakeList"), |tx| {
            Box::pin(write_list(tx, module, &checked))
        })
        .await;
    written.map_err(|fault| (next, fault))?;
    Ok(Due::Taken)
}

async fn alert<M: Owner>(ground: &Ground<M>, ctx: &mut Context) -> bool {
    let boundary = Boundary::new("program.Lists", "alert", Moment::BeforeChange);
    ground.boundaries.step_boundary(boundary);
    let records = [Record::signal(Signal::RulesSignatureInvalid)];
    let cause = Cause::operation("kit.Alert");
    let written = ground
        .journal
        .write_alone(ctx, ground.module, cause, &records);
    written.await.is_ok()
}

/// Takes every list that is due.
pub async fn take_lists<M: Owner>(
    ground: &Ground<M>,
    home: Home,
    copies: &Copies,
    random: &dyn Random,
    alerted: &mut Alerted,
) {
    for (owner, told) in ListOwner::ALL.into_iter().zip(alerted.0.iter_mut()) {
        loop {
            let Some(mut ctx) = context(&ground.database, random, "program") else {
                return;
            };
            match next_list(ground, home, copies, owner, &mut ctx).await {
                Ok(Due::Taken) => {}
                Ok(Due::Nothing) => break,
                Err((number, fault)) => {
                    let new = fault != ListFault::Database && *told != number;
                    if new && alert(ground, &mut ctx).await {
                        *told = number;
                    }
                    break;
                }
            }
        }
    }
}

/// Runs [`take_lists`] until the task is dropped.
pub async fn keep_lists<M: Owner>(
    ground: Arc<Ground<M>>,
    home: Home,
    copies: Copies,
    random: Arc<dyn Random>,
) {
    let mut alerted = Alerted::default();
    loop {
        take_lists(&ground, home, &copies, random.as_ref(), &mut alerted).await;
        tokio::time::sleep(EVERY).await;
    }
}

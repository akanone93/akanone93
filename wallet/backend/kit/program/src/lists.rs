// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The lists of the owners on both sides (`IDN-054`). An owner publishes them with a
//! [`Publisher`]; the job of a part takes them in the order of their numbers from the folder into
//! which they are delivered, `identity/1`, `identity/2` and so on. A list that cannot be taken
//! changes nothing and alerts.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use kit_db::{Cause, Context, Owner};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{Instant, Random};
use kit_record::{Record, Signal};
use kit_request::{
    Home, LONGEST_LIST, ListFault, ListItem, ListKeys, ListOwner, check_list, last_list, make_list,
    write_list,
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

/// The numbers of the lists in a folder; nothing if it cannot be read.
fn numbers(folder: &Path) -> Option<impl Iterator<Item = i64>> {
    let found = std::fs::read_dir(folder).ok()?;
    let names = found.filter_map(Result::ok).map(|entry| entry.file_name());
    Some(names.filter_map(|name| name.to_str()?.parse::<i64>().ok()))
}

fn later_waits(folder: &Path, next: i64) -> bool {
    numbers(folder).is_some_and(|mut numbers| numbers.any(|number| number > next))
}

/// Why no list was published.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublishFault {
    /// The list cannot be made or signed.
    List(ListFault),
    /// The folder cannot be read or written.
    Folder,
}

/// The lists of one owner: `identity` and `staff` call [`Publisher::publish`] from a job that
/// runs more often than every 5 s, also when nothing has ended, because a part refuses every
/// person once its last list is that old.
pub struct Publisher {
    folder: PathBuf,
    home: Home,
    owner: ListOwner,
    boundaries: Boundaries,
    last: Option<i64>,
}

impl Publisher {
    /// The publisher of an owner into the folder with one folder for each owner.
    #[must_use]
    pub const fn new(
        folder: PathBuf,
        home: Home,
        owner: ListOwner,
        boundaries: Boundaries,
    ) -> Self {
        Self {
            folder,
            home,
            owner,
            boundaries,
            last: None,
        }
    }

    /// Writes the next list, complete up to `at`, and returns its number. The first list has
    /// to hold the keys of tokens. A list is never written over: a number that another
    /// instance has taken is skipped to the one after it.
    ///
    /// # Errors
    /// See [`PublishFault`].
    pub fn publish(
        &mut self,
        at: Instant,
        items: &[ListItem],
        sign: &dyn Fn(&[u8]) -> Option<Vec<u8>>,
    ) -> Result<i64, PublishFault> {
        let folder = self.folder.join(self.owner.name());
        let unusable = |_| PublishFault::Folder;
        let mut last = match self.last {
            Some(last) => last,
            None => numbers(&folder)
                .ok_or(PublishFault::Folder)?
                .max()
                .unwrap_or(0),
        };
        loop {
            let next = last.checked_add(1).ok_or(PublishFault::Folder)?;
            let signed = make_list(self.owner, self.home, next, at, items, sign)
                .map_err(PublishFault::List)?;
            let unfinished = folder.join(format!(".{next}.{}", std::process::id()));
            std::fs::write(&unfinished, signed).map_err(unusable)?;
            let boundary = Boundary::new("program.Lists", "publish", Moment::BeforeSending);
            self.boundaries.step_boundary(boundary);
            let linked = std::fs::hard_link(&unfinished, folder.join(next.to_string()));
            std::fs::remove_file(&unfinished).map_err(unusable)?;
            match linked {
                Ok(()) => {
                    self.last = Some(next);
                    return Ok(next);
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => last = next,
                Err(_) => return Err(PublishFault::Folder),
            }
        }
    }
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

/// [`keep_lists`] where lists arrive; else it waits until the task is dropped.
pub(crate) async fn keep_if<M: Owner>(
    ground: Arc<Ground<M>>,
    home: Home,
    copies: Option<Copies>,
    random: Arc<dyn Random>,
) {
    match copies {
        Some(copies) => keep_lists(ground, home, copies, random).await,
        None => std::future::pending().await,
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

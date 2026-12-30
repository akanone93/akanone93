// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The lists of the owners on the side that takes them (`IDN-054`). The job of a part asks the
//! owner for the lists from the next number on, over the protected connections between the
//! parts, checks each one before anything of it is read and takes them in their order. A list
//! that cannot be taken changes nothing and alerts; without a fresh list every person of that
//! owner is refused.

use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use kit_db::{Cause, Context, Owner};
use kit_flow::{Boundary, Moment};
use kit_ids::Random;
use kit_record::{Record, Signal};
use kit_request::{
    Home, ListFault, ListKeys, ListOwner, check_list, last_list, list_of_text, write_list,
};

use crate::client::{Request, Target, call};
use crate::ground::Ground;
use crate::part::context;
use crate::tls::{CertificateSource, Time};

/// How often an owner is asked; an end takes effect within 5 s (`IDN-054`).
const EVERY: Duration = Duration::from_millis(500);
/// The longest time of one question.
const ASK: Duration = Duration::from_secs(2);
/// How often a broken connection is tried again at once, before the next turn.
const AT_ONCE: u32 = 3;
/// The most answers of one turn, so that one owner cannot keep the job for ever.
const MOST_ANSWERS: u32 = 500;

/// The lists from a number on, or nothing if the owner did not answer.
pub type Given<'a> = Pin<Box<dyn Future<Output = Option<Vec<Vec<u8>>>> + Send + 'a>>;

/// Who gives the lists of one owner.
pub trait Giver: Send + Sync + 'static {
    /// The kept lists from this number on, in their order.
    fn give(&self, from: i64) -> Given<'_>;

    /// The keys and assignments of staff with their signatures, as `staff.WatchLists` answers
    /// from the first number on. Only the owner of the lists of staff has them.
    fn rights(&self) -> Rights<'_> {
        Box::pin(std::future::ready(None))
    }
}

/// The bytes of such an answer, or nothing if the owner did not answer.
pub type Rights<'a> = Pin<Box<dyn Future<Output = Option<Vec<u8>>> + Send + 'a>>;

/// The lists of one owner and where they come from.
pub struct Source {
    /// Whose lists.
    pub owner: ListOwner,
    /// Who gives them.
    pub giver: Arc<dyn Giver>,
}

/// Where the lists come from and who signs them.
pub struct Copies {
    /// One source for each owner that the part believes.
    pub sources: Vec<Source>,
    /// The installed keys.
    pub keys: ListKeys,
}

/// The program that holds the module of an owner, asked over the network.
pub struct Remote {
    /// This program.
    pub home: Home,
    /// The owner.
    pub target: Target,
    /// The certificates of this program.
    pub source: Arc<dyn CertificateSource>,
    /// The clock.
    pub time: Time,
}

/// The lists of an answer of the owner; nothing for an answer that cannot be read.
fn read(body: &[u8]) -> Option<Vec<Vec<u8>>> {
    let answer: serde_json::Value = serde_json::from_slice(body).ok()?;
    let answer = answer.as_object()?;
    let Some(lists) = answer.get("lists") else {
        return Some(Vec::new());
    };
    let lists = lists.as_array()?.iter();
    lists.map(|list| list_of_text(list.as_str()?)).collect()
}

impl Giver for Remote {
    fn give(&self, from: i64) -> Given<'_> {
        Box::pin(async move {
            let body = format!("{{\"listsFrom\":\"{from}\"}}");
            let operation = match self.target.part {
                part if part.hosts(kit_contract::Module::Identity) => "WatchEnded",
                _ => "WatchLists",
            };
            let request = Request {
                operation,
                module: None,
                purpose: "",
                body: body.as_bytes(),
                time: ASK,
                headers: &[],
            };
            let source = self.source.clone();
            let answer = call(source, self.home, &self.target, request, self.time.clone());
            let answer = answer.await.ok().filter(|answer| answer.status == 200)?;
            read(&answer.body)
        })
    }

    fn rights(&self) -> Rights<'_> {
        Box::pin(async move {
            if self.target.part.hosts(kit_contract::Module::Identity) {
                return None;
            }
            let request = Request {
                operation: "WatchLists",
                module: None,
                purpose: "",
                body: b"{\"afterVersion\":\"0\"}",
                time: ASK,
                headers: &[],
            };
            let source = self.source.clone();
            let answer = call(source, self.home, &self.target, request, self.time.clone());
            let answer = answer.await.ok().filter(|answer| answer.status == 200)?;
            Some(answer.body)
        })
    }
}

/// What has been told of for each owner, so that one fault alerts once.
#[derive(Default)]
pub struct Alerted([i64; 2]);

/// Checks one list and takes it. The database takes the next number only.
async fn take_one<M: Owner>(
    ground: &Ground<M>,
    home: Home,
    keys: &ListKeys,
    owner: ListOwner,
    ctx: &mut Context,
    bytes: &[u8],
) -> Result<i64, ListFault> {
    let checked = check_list(bytes, owner, home, keys)?;
    let boundary = Boundary::new("program.Lists", "take", Moment::BeforeChange);
    ground.boundaries.step_boundary(boundary);
    let module = ground.module;
    let written = ctx
        .transaction_boxed(Cause::operation("kit.TakeList"), |tx| {
            Box::pin(write_list(tx, module, &checked))
        })
        .await;
    written.map(|()| checked.number())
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

/// Takes what one owner gives until it gives nothing more.
async fn take_of<M: Owner>(
    ground: &Ground<M>,
    home: Home,
    keys: &ListKeys,
    source: &Source,
    random: &dyn Random,
    told: &mut i64,
) {
    let mut broken = 0_u32;
    for _ in 0..MOST_ANSWERS {
        let Some(mut ctx) = context(&ground.database, random, "program") else {
            return;
        };
        let Ok(last) = last_list(&mut ctx, ground.module, source.owner).await else {
            return;
        };
        let next = last.saturating_add(1);
        let Some(lists) = source.giver.give(next).await else {
            broken = broken.saturating_add(1);
            if broken < AT_ONCE {
                continue;
            }
            return;
        };
        if lists.is_empty() {
            return;
        }
        for bytes in lists {
            let taken = take_one(ground, home, keys, source.owner, &mut ctx, &bytes).await;
            if let Err(fault) = taken {
                let new = fault != ListFault::Database && *told != next;
                if new && alert(ground, &mut ctx).await {
                    *told = next;
                }
                return;
            }
        }
    }
}

/// Takes every list that is due.
pub async fn take_lists<M: Owner>(
    ground: &Ground<M>,
    home: Home,
    copies: &Copies,
    random: &dyn Random,
    alerted: &mut Alerted,
) {
    for source in &copies.sources {
        let [identity, staff] = &mut alerted.0;
        let told = match source.owner {
            ListOwner::Identity => identity,
            ListOwner::Staff => staff,
        };
        take_of(ground, home, &copies.keys, source, random, told).await;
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

/// Runs [`take_lists`] until the task is dropped. A slow owner does not hold up the other.
pub async fn keep_lists<M: Owner>(
    ground: Arc<Ground<M>>,
    home: Home,
    copies: Copies,
    random: Arc<dyn Random>,
) {
    let Copies { sources, keys } = copies;
    let mut running = tokio::task::JoinSet::new();
    for source in sources {
        let (ground, random) = (ground.clone(), random.clone());
        let copies = Copies {
            sources: vec![source],
            keys: keys.clone(),
        };
        running.spawn(async move {
            let mut alerted = Alerted::default();
            loop {
                take_lists(&ground, home, &copies, random.as_ref(), &mut alerted).await;
                tokio::time::sleep(EVERY).await;
            }
        });
    }
    // A job ends only if it has broken: then the program ends.
    running.join_next().await;
}

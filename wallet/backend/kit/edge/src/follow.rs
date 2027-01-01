// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Follows the list of what an owner, `identity` or `staff`, has ended (`IDN-054`). Until the first list is taken,
//! and as soon as none comes for 5 s, no call with a session passes.

use std::sync::Arc;
use std::time::Duration;

use kit_ids::SystemClock;
use kit_request::{Followed, Home, ListOwner, list_of_text};
use kit_wire::call::{Place, Request, Steps, call};
use kit_wire::tls::CertificateSource;
use serde_json::Value;

const EVERY: Duration = Duration::from_secs(1);
const ASK: Duration = Duration::from_secs(3);
/// The most answers that are asked for in a row.
const MOST_ANSWERS: usize = 200;

/// The program of the owner.
pub struct Owner {
    /// Whose lists they are.
    pub owner: ListOwner,
    /// Where it is.
    pub place: Place<'static>,
    /// This program.
    pub home: Home,
    /// Its certificate.
    pub source: Arc<dyn CertificateSource>,
}

fn lists(body: &[u8]) -> Option<Vec<Vec<u8>>> {
    let answer: Value = serde_json::from_slice(body).ok()?;
    let Some(lists) = answer.as_object()?.get("lists") else {
        return Some(Vec::new());
    };
    let lists = lists.as_array()?.iter();
    lists.map(|list| list_of_text(list.as_str()?)).collect()
}

impl Owner {
    async fn give(&self, from: i64) -> Option<Vec<Vec<u8>>> {
        let body = format!("{{\"listsFrom\":\"{from}\"}}");
        let request = Request {
            operation: match self.owner {
                ListOwner::Identity => "WatchEnded",
                ListOwner::Staff => "WatchLists",
            },
            module: None,
            purpose: "",
            body: body.as_bytes(),
            time: ASK,
            headers: &[],
        };
        let (source, clock) = (self.source.clone(), Arc::new(SystemClock));
        let answer = call(
            source,
            self.home,
            self.place,
            request,
            clock,
            Steps(&|_| {}),
        )
        .await;
        lists(&answer.ok().filter(|answer| answer.status == 200)?.body)
    }

    /// Takes what is there until nothing more comes. What is refused is asked for again.
    async fn take(&self, copy: &Followed) {
        for _ in 0..MOST_ANSWERS {
            let Some(lists) = self.give(copy.next()).await else {
                return;
            };
            let none = lists.is_empty();
            if none || lists.iter().any(|list| copy.take(list).is_err()) {
                return;
            }
        }
    }

    /// Follows for as long as the program runs.
    pub async fn follow(&self, copy: &Followed) {
        loop {
            self.take(copy).await;
            tokio::time::sleep(EVERY).await;
        }
    }
}

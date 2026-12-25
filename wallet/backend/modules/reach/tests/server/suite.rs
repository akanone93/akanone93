// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module passes the suite of its interface, for every operation that is built.

use core::future::{Future, ready};

use kit_contract::suite::{Bench, run};
use kit_contract::{Body, Call, Door, Halted, Operation, enter, leave, unknown_operation};
use kit_db::{Cause, DbError};
use kit_errors::codes::reach::Reach;
use reach::{CASES, OPERATIONS, ReachApi, ReachError, ReachModule, op};

use crate::world::{PERSON, Settings, World, module};

const BUILT: [&str; 4] = [
    "GetLanguages",
    "GetPreferences",
    "SetPreferences",
    "CheckUssdAccess",
];
/// Cases whose state no built operation can reach.
const ELSEWHERE: [&str; 2] = ["WLT-2450", "WLT-2475"];

fn built() -> &'static [Operation] {
    static OWN: std::sync::OnceLock<Vec<Operation>> = std::sync::OnceLock::new();
    OWN.get_or_init(|| {
        let own = OPERATIONS.iter().filter(|o| BUILT.contains(&o.name));
        own.copied().collect()
    })
}

struct Real(World, ReachModule);

/// Runs a changing operation in a transaction of its own, which a refusal takes back.
macro_rules! writes {
    ($real:ident, $call:ident, $request:ident, $op:ty, $method:ident) => {{
        let (admitted, request) = enter::<$op>($call, $request)?;
        let module = &$real.1;
        let mut context = $real.0.context();
        let outcome = context
            .transaction_boxed(
                Cause::operation(concat!("reach.", stringify!($method))),
                |tx| {
                    let (admitted, request) = (&admitted, request.clone());
                    Box::pin(async move {
                        Ok::<_, DbError>(module.$method(tx, admitted, request).await)
                    })
                },
            )
            .await;
        Ok(leave(&outcome.unwrap()?))
    }};
}

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        built()
    }

    async fn call(&self, call: &Call, name: &str, request: Body) -> Result<Body, Halted> {
        let ctx = &mut self.0.context();
        match name {
            "GetLanguages" => {
                let (admitted, request) = enter::<op::GetLanguages>(call, request)?;
                Ok(leave(&self.1.get_languages(ctx, &admitted, request).await?))
            }
            "GetPreferences" => {
                let (admitted, request) = enter::<op::GetPreferences>(call, request)?;
                Ok(leave(
                    &self.1.get_preferences(ctx, &admitted, request).await?,
                ))
            }
            "SetPreferences" => {
                writes!(self, call, request, op::SetPreferences, set_preferences)
            }
            "CheckUssdAccess" => {
                let (admitted, request) = enter::<op::CheckUssdAccess>(call, request)?;
                let answer = self.1.check_ussd_access(ctx, &admitted, request).await;
                Ok(leave(&answer?))
            }
            _ => Err(unknown_operation()),
        }
    }
}

struct Stage;

impl Bench for Stage {
    type Door = Real;

    async fn stage(&self, given: &str) -> Real {
        let world = World::new().await;
        world.choose(PERSON, "'on'");
        let mut settings = Settings::usual();
        if given == "ussd is not enabled" {
            settings.ussd = settings.ussd.map(|mut ussd| {
                ussd.channel_allowed = false;
                ussd
            });
        }
        Real(world, module(settings))
    }

    fn effects(&self, door: &Real) -> impl Future<Output = usize> + Send {
        let changes = "SELECT count(*) FROM reach.answer";
        ready(door.0.count(changes))
    }
}

// Verifies: RCH-064, PLT-040. The operations that are built pass the suite of the interface.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_suite_for_what_is_built() {
    // One case stands on one line.
    let cases: Vec<&str> = CASES
        .lines()
        .filter(|line| {
            BUILT
                .iter()
                .any(|name| line.contains(&format!("\"operation\": \"{name}\"")))
        })
        .filter(|line| !ELSEWHERE.iter().any(|code| line.contains(code)))
        .map(|line| line.trim().trim_end_matches(','))
        .collect();
    let cases = format!("[{}]", cases.join(","));
    let refused: Vec<_> = cases
        .match_indices("WLT-")
        .map(|(at, _)| &cases[at..at + 8])
        .collect();
    let elsewhere: Vec<_> = Reach::ALL
        .iter()
        .copied()
        .filter(|code| !refused.iter().any(|named| *named == code.to_string()))
        .collect();
    let found = Box::pin(run::<_, ReachError>(&Stage, built(), &cases, &elsewhere)).await;
    assert_eq!(found, Vec::<String>::new());
}

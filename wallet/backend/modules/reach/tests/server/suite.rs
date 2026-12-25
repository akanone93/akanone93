// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module passes the suite of its interface, for every operation that is built.

use core::future::{Future, ready};

use kit_contract::suite::{Bench, run};
use kit_contract::{Body, Call, Door, Halted, Operation, enter, leave, unknown_operation};
use kit_db::{Cause, DbError};
use kit_errors::codes::reach::Reach;
use reach::{CASES, OPERATIONS, ReachApi, ReachContractType, ReachError, ReachModule, op};

use crate::world::{PERSON, Products, Settings, World, module_with, product};

const BUILT: [&str; 10] = [
    "GetLanguages",
    "GetPreferences",
    "SetPreferences",
    "CheckUssdAccess",
    "CheckMerchantCategory",
    "GetWindowOffer",
    "SwitchWindow",
    "LeaveWindow",
    "GetBoardReport",
    "GetAccessMeasures",
];
/// Cases whose state no built operation can reach.
const ELSEWHERE: [&str; 4] = ["WLT-2450", "WLT-2451", "WLT-2470", "WLT-2475"];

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
            "SwitchWindow" => writes!(self, call, request, op::SwitchWindow, switch_window),
            "LeaveWindow" => writes!(self, call, request, op::LeaveWindow, leave_window),
            "CheckMerchantCategory" => {
                let (admitted, request) = enter::<op::CheckMerchantCategory>(call, request)?;
                let answer = self
                    .1
                    .check_merchant_category(ctx, &admitted, request)
                    .await;
                Ok(leave(&answer?))
            }
            "GetWindowOffer" => {
                let (admitted, request) = enter::<op::GetWindowOffer>(call, request)?;
                Ok(leave(
                    &self.1.get_window_offer(ctx, &admitted, request).await?,
                ))
            }
            "GetBoardReport" => {
                let (admitted, request) = enter::<op::GetBoardReport>(call, request)?;
                Ok(leave(
                    &self.1.get_board_report(ctx, &admitted, request).await?,
                ))
            }
            "CheckUssdAccess" => {
                let (admitted, request) = enter::<op::CheckUssdAccess>(call, request)?;
                let answer = self.1.check_ussd_access(ctx, &admitted, request).await;
                Ok(leave(&answer?))
            }
            "GetAccessMeasures" => {
                let (admitted, request) = enter::<op::GetAccessMeasures>(call, request)?;
                let answer = self.1.get_access_measures(ctx, &admitted, request).await;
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
        let mut second = product("other", ReachContractType::Lease);
        "second".clone_into(&mut second.window);
        settings.window.products.push(second);
        let mut products = Products::default();
        match given {
            "no approval document" => {
                settings
                    .window
                    .products
                    .iter_mut()
                    .for_each(|p| p.approval = None);
            }
            "interest-bearing products are open" => products.bearing = Some(vec!["deposit"]),
            "a blocked category" => world.join(PERSON, "islamic"),
            _ => {}
        }
        Real(world, module_with(settings, products))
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

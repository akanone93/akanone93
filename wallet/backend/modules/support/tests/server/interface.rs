// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The built operations pass the checks of their interface on a real database.

use core::future::Future;

use kit_contract::suite::Bench;
use kit_contract::{Body, Call, Declared, Door, Halted, Operation, enter, leave};
use kit_db::Cause;
use kit_errors::Code;
use serde_json::{Value, json};
use support::{Finding, OPERATIONS, SupportApi, SupportError, op};

use crate::world::{OTHER, PERSON, Stop, Verdicts, World, cnv, cnv_uuid};

const BUILT: [&str; 11] = [
    "SearchHelp",
    "GetArticle",
    "RateArticle",
    "StartConversation",
    "SendMessage",
    "UploadFile",
    "SolveConversation",
    "ListConversations",
    "GetConversation",
    "ReplyConversation",
    "HandOver",
];

struct Real {
    world: World,
    before: usize,
}

fn counted(world: &World) -> usize {
    let count = world.db.ask(
        "SELECT (SELECT count(*) FROM support.request)
            + (SELECT count(*) FROM support.message)
            + (SELECT count(*) FROM support.part)
            + (SELECT count(*) FROM support.article_feedback)",
    );
    count.trim().parse().unwrap()
}

macro_rules! reads {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $door.world.context();
        let answer = SupportApi::$method(&$door.world.module, &mut context, &admitted, request)
            .await
            .map_err(|refusal| Halted::from(refusal.pass()))?;
        Ok(leave(&answer))
    }};
}

macro_rules! writes {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let name = <op::$op as Declared>::OPERATION.full_name;
        let api = &$door.world.module;
        let mut context = $door.world.context();
        let answer = context
            .transaction_boxed(Cause::operation(name), |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(async move {
                    SupportApi::$method(api, tx, admitted, request)
                        .await
                        .map_err(Stop::from)
                })
            })
            .await
            .map_err(|stop| Halted::from(stop.refusal().pass()))?;
        Ok(leave(&answer))
    }};
}

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        match operation {
            "SearchHelp" => reads!(self, call, request, SearchHelp, search_help),
            "GetArticle" => reads!(self, call, request, GetArticle, get_article),
            "RateArticle" => writes!(self, call, request, RateArticle, rate_article),
            "StartConversation" => {
                writes!(self, call, request, StartConversation, start_conversation)
            }
            "SendMessage" => writes!(self, call, request, SendMessage, send_message),
            "UploadFile" => writes!(self, call, request, UploadFile, upload_file),
            "SolveConversation" => {
                writes!(self, call, request, SolveConversation, solve_conversation)
            }
            "ListConversations" => {
                reads!(self, call, request, ListConversations, list_conversations)
            }
            "GetConversation" => {
                reads!(self, call, request, GetConversation, get_conversation)
            }
            "ReplyConversation" => {
                writes!(self, call, request, ReplyConversation, reply_conversation)
            }
            "HandOver" => writes!(self, call, request, HandOver, hand_over),
            other => panic!("no operation {other}"),
        }
    }
}

struct Stage;

impl Bench for Stage {
    type Door = Real;

    async fn stage(&self, given: &str) -> Real {
        let world = World::new().await;
        world.conversation('1', PERSON);
        world.conversation('2', OTHER);
        // The first conversation was answered after 600 s: the median of its team.
        world.set(
            "conversation",
            &format!(
                "UPDATE support.conversation SET first_answered_at = created_at + interval '600 s'
                 WHERE id = '{}'",
                cnv_uuid(&cnv('1'))
            ),
        );
        match given {
            "a second request" => world.conversation('3', PERSON),
            "the limit of open conversations is reached" => {
                world.conversation('3', PERSON);
                world.conversation('4', PERSON);
            }
            "the type is not allowed" => world.stub.state().settings.file_max_bytes = 3,
            "the scanner rejected the file" => {
                world.stub.state().scan = Some(Verdicts(Some(Finding::Infected)));
                world.set(
                    "attachment",
                    &format!(
                        "INSERT INTO support.attachment (id, conversation_id, upload_key, scan,
                             cause_id)
                         VALUES (gen_random_uuid(), '{}', '00000000-0000-4000-8000-000000000001',
                             'rejected', gen_random_uuid())",
                        cnv_uuid(&cnv('1'))
                    ),
                );
            }
            _ => {}
        }
        let before = counted(&world);
        Real { world, before }
    }

    fn effects(&self, door: &Real) -> impl Future<Output = usize> + Send {
        core::future::ready(counted(&door.world) - door.before)
    }
}

/// The table and the samples of the built operations; the codes that only others give.
#[tokio::test(flavor = "multi_thread")]
async fn the_built_operations_pass_the_suite() {
    let table: Vec<Operation> = OPERATIONS
        .iter()
        .filter(|o| BUILT.contains(&o.name))
        .copied()
        .collect();
    let mut cases: Value = serde_json::from_str(support::CASES).unwrap();
    let rows = cases.as_array_mut().unwrap();
    rows.retain(|c| BUILT.contains(&c["operation"].as_str().unwrap()));
    let cases = json!(rows).to_string();
    let shown: Vec<&str> = ["WLT-2301", "WLT-2302", "WLT-2303", "WLT-2304"].to_vec();
    let elsewhere: Vec<Code> = <SupportError as kit_contract::ContractError>::documented()
        .iter()
        .filter(|c| !shown.contains(&c.to_string().as_str()))
        .copied()
        .collect();
    let table = Box::leak(table.into_boxed_slice());
    let run = kit_contract::suite::run::<_, SupportError>(&Stage, table, &cases, &elsewhere);
    let found = Box::pin(run).await;
    assert_eq!(found, Vec::<String>::new());
}

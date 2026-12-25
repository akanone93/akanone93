// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The real module passes the suite of its interface; the operations of later steps answer
//! `FeatureDisabled`.

use core::future::{Future, ready};

use kit_contract::suite::Bench;
use kit_contract::testing::{COMPANY, OTHER_PERSON, PERSON};
use kit_contract::{Body, Call, Door, Halted, Operation, Refusal, enter, leave};
use kit_db::{Cause, DbError};
use kit_errors::GeneralError;
use marketplace::{CASES, MarketApi, MarketError, OPERATIONS, op};
use serde_json::Value;

use crate::world::{World, art};

macro_rules! reads {
    ($world:ident, $call:ident, $request:ident, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $world.context();
        let done = $world
            .module
            .$method(&mut context, &admitted, request)
            .await;
        Ok(leave(&done?))
    }};
}

macro_rules! acts {
    ($world:ident, $call:ident, $request:ident, $op:ident, $method:ident) => {
        reads!($world, $call, $request, $op, $method)
    };
}

enum Stop {
    Refused(Refusal<MarketError>),
    Database,
}

impl From<DbError> for Stop {
    fn from(_: DbError) -> Self {
        Self::Database
    }
}

/// The change stands in the transaction of the caller, which a refusal takes back.
macro_rules! writes {
    ($world:ident, $call:ident, $request:ident, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let module = &$world.module;
        let mut context = $world.context();
        let outcome = context
            .transaction_boxed(
                Cause::operation(concat!("market.", stringify!($op))),
                |tx| {
                    let (admitted, request) = (&admitted, request.clone());
                    Box::pin(async move {
                        let done = module.$method(tx, admitted, request).await;
                        done.map_err(Stop::Refused)
                    })
                },
            )
            .await;
        match outcome {
            Ok(answer) => Ok(leave(&answer)),
            Err(Stop::Refused(refusal)) => Err(refusal.into()),
            Err(Stop::Database) => {
                let error = GeneralError::StoppedForSafety;
                Err(Refusal::<MarketError>::from(error).into())
            }
        }
    }};
}

impl Door for World {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, name: &str, request: Body) -> Result<Body, Halted> {
        match name {
            "GetHealth" => reads!(self, call, request, GetHealth, get_health),
            "GetOfferReport" => reads!(self, call, request, GetOfferReport, get_offer_report),
            "GetPartner" => reads!(self, call, request, GetPartner, get_partner),
            "GetPaymentState" => reads!(self, call, request, GetPaymentState, get_payment_state),
            "GetPoints" => reads!(self, call, request, GetPoints, get_points),
            "GetStatement" => reads!(self, call, request, GetStatement, get_statement),
            "GetTestArea" => reads!(self, call, request, GetTestArea, get_test_area),
            "GetVersion" => reads!(self, call, request, GetVersion, get_version),
            "ListAccess" => reads!(self, call, request, ListAccess, list_access),
            "ListAllOffers" => reads!(self, call, request, ListAllOffers, list_all_offers),
            "ListDataRequests" => reads!(self, call, request, ListDataRequests, list_data_requests),
            "ListMiniApps" => reads!(self, call, request, ListMiniApps, list_mini_apps),
            "ListOffers" => reads!(self, call, request, ListOffers, list_offers),
            "ListPartners" => reads!(self, call, request, ListPartners, list_partners),
            "ListPayments" => reads!(self, call, request, ListPayments, list_payments),
            "ListVersions" => reads!(self, call, request, ListVersions, list_versions),
            "CancelPayment" => writes!(self, call, request, CancelPayment, cancel_payment),
            "ConfirmDeletion" => writes!(self, call, request, ConfirmDeletion, confirm_deletion),
            "CreateReferral" => writes!(self, call, request, CreateReferral, create_referral),
            "PauseOffer" => writes!(self, call, request, PauseOffer, pause_offer),
            "PutContacts" => writes!(self, call, request, PutContacts, put_contacts),
            "PutMiniApp" => writes!(self, call, request, PutMiniApp, put_mini_app),
            "RequestPayment" => writes!(self, call, request, RequestPayment, request_payment),
            "ResetTestArea" => writes!(self, call, request, ResetTestArea, reset_test_area),
            "ReviewVersion" => writes!(self, call, request, ReviewVersion, review_version),
            "RotateKey" => writes!(self, call, request, RotateKey, rotate_key),
            "StartRollout" => writes!(self, call, request, StartRollout, start_rollout),
            "StopMiniApp" => writes!(self, call, request, StopMiniApp, stop_mini_app),
            "ApplyAsPartner" => acts!(self, call, request, ApplyAsPartner, apply_as_partner),
            "ApproveMandate" => acts!(self, call, request, ApproveMandate, approve_mandate),
            "ChargeMandate" => acts!(self, call, request, ChargeMandate, charge_mandate),
            "DecidePartner" => acts!(self, call, request, DecidePartner, decide_partner),
            "EndMandate" => acts!(self, call, request, EndMandate, end_mandate),
            "ExchangeCode" => acts!(self, call, request, ExchangeCode, exchange_code),
            "GetProfile" => acts!(self, call, request, GetProfile, get_profile),
            "OpenMiniApp" => acts!(self, call, request, OpenMiniApp, open_mini_app),
            "PreparePayment" => acts!(self, call, request, PreparePayment, prepare_payment),
            "PutOffer" => acts!(self, call, request, PutOffer, put_offer),
            "RedeemPoints" => acts!(self, call, request, RedeemPoints, redeem_points),
            "RefundPayment" => acts!(self, call, request, RefundPayment, refund_payment),
            "RequestScopes" => acts!(self, call, request, RequestScopes, request_scopes),
            "ResumeMiniApp" => acts!(self, call, request, ResumeMiniApp, resume_mini_app),
            "SubmitVersion" => acts!(self, call, request, SubmitVersion, submit_version),
            _ => Err(Refusal::<MarketError>::from(GeneralError::NotFound).into()),
        }
    }
}

struct Real;

/// A person whose own referral was refused for a tie.
fn refused_as_referee(world: &World) {
    world.seed(
        "market.referral_link",
        &format!(
            "INSERT INTO market.referral_link (party_id, code, cause_id)
             VALUES ('{OTHER_PERSON}', repeat('a', 16), gen_random_uuid())"
        ),
    );
    world.seed(
        "market.referral",
        &format!(
            "INSERT INTO market.referral (referrer_id, referee_id, state, reason, movement_id,
                 cause_id)
             VALUES ('{OTHER_PERSON}', '{PERSON}', 'refused', 'referral.device',
                 'mov_01jv000000e00800000000000a', gen_random_uuid())"
        ),
    );
}

/// The situation that a sample names.
async fn situation(given: &str) -> World {
    if given == "no partner yet" {
        return World::empty().await;
    }
    if given == "an application with staff" {
        let world = World::empty().await;
        world.add_partner("0a", COMPANY, "checking");
        return world;
    }
    let world = World::new().await;
    world.campaigns();
    match given {
        "an access" => {
            world.granted();
            world.granted_to_another();
        }
        "a deletion is asked" => {
            world.granted();
            world.seed(
                "market.access",
                "UPDATE market.access SET deletion_state = 'told',
                 deletion_asked_at = transaction_timestamp(),
                 deletion_due_at = transaction_timestamp() + interval '30 days'",
            );
            world.granted_to_another();
        }
        "WLT-2224" => refused_as_referee(&world),
        "limits" => world.with_limits(100_000),
        "a payment" => world.payments("paid"),
        "an open payment" | "WLT-2231" => world.payments("open"),
        "WLT-2222" => {
            world.payments("open");
            world.seed(
                "market.coupon_failure",
                &format!(
                    "INSERT INTO market.coupon_failure (party_id, cause_id)
                     SELECT '{PERSON}', gen_random_uuid() FROM generate_series(1, 5)"
                ),
            );
        }
        "WLT-2223" => {
            world.payments("open");
            world.coupon_offer("0c", "tok-1", 100, "partner", 1);
            world.seed(
                "market.offer",
                "UPDATE market.offer SET state = 'paused' WHERE id LIKE '%0c'",
            );
        }
        "WLT-2207" => {
            world.payments("open");
            world.seed(
                "market.payment_request",
                "UPDATE market.payment_request SET reference = 'tok-1', amount = 400
                 WHERE id LIKE '%0a'",
            );
        }
        "a mandate" => world.mandates(1000),
        "a report" => {
            world.payments("paid");
            world.seed(
                "market.health_report",
                "INSERT INTO market.health_report (report_id, mini_app_id, calls, errors,
                    complaints, received_at, cause_id)
                 SELECT 'r-1', id, 100, 1, 2, transaction_timestamp(), gen_random_uuid()
                 FROM market.mini_app WHERE id LIKE '%0a'",
            );
        }
        "WLT-2210" => world.mandates(400),
        "WLT-2208" => world.with_limits(400),
        "WLT-2209" => world.payments("cancelled"),
        "WLT-2230" => {
            world.with_limits(100_000);
            world.seed(
                "market.partner_key",
                "INSERT INTO market.partner_key (fingerprint, partner_id, environment,
                    ended_at, cause_id)
                 SELECT repeat('f', 64), id, 'live', transaction_timestamp(), gen_random_uuid()
                 FROM market.partner WHERE id LIKE '%0a'",
            );
        }
        "WLT-2205" => world.seed("market.version", "UPDATE market.version SET scopes = '{}'"),
        "a draft" => world.add_version("0a", 2, "draft", &art('b')),
        "a version in the test area" => world.add_version("0a", 2, "testing", &art('b')),
        "a reviewed version" => world.add_version("0a", 2, "approved", &art('b')),
        "the mini app is stopped" => world.stopped(),
        "the partner is suspended" => world.seed(
            "market.partner",
            "UPDATE market.partner SET state = 'suspended', stoppers = '{system}'
             WHERE contract_ref = 'doc.contract' AND id LIKE '%0a'",
        ),
        "an age limit" => {
            world.seed("market.version", "UPDATE market.version SET age_limit = 18");
            world.others.said().age = Some(16);
        }
        _ => {}
    }
    world
}

struct Staged {
    world: World,
    before: usize,
}

impl Door for Staged {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, name: &str, request: Body) -> Result<Body, Halted> {
        self.world.call(call, name, request).await
    }
}

impl Bench for Real {
    type Door = Staged;

    fn stage(&self, given: &str) -> impl Future<Output = Staged> + Send {
        let given = given.to_owned();
        async move {
            let world = situation(&given).await;
            let before = world.changes();
            Staged { world, before }
        }
    }

    fn effects(&self, door: &Staged) -> impl Future<Output = usize> + Send {
        ready(door.world.changes() - door.before)
    }
}

/// The operations of later steps; the list only gets shorter.
const LATER: [&str; 1] = ["RotateKey"];

// Verifies: DLV-004, DLV-006.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_suite() {
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    let later: Vec<String> = cases
        .iter()
        .filter(|case| LATER.contains(&case["operation"].as_str().unwrap()))
        .map(|case| format!("{}: ", case["name"].as_str().unwrap()))
        .chain(LATER.iter().map(|name| format!("market.{name}: ")))
        .collect();
    let mut findings = Box::pin(marketplace::suite::run(&Real)).await;
    findings.retain(|finding| !later.iter().any(|name| finding.starts_with(name)));
    // A request without fields has no second content under the same key.
    findings.retain(|f| f != "market.CreateReferral: needs a second sample with another request");
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

// Verifies: DLV-004.
#[tokio::test(flavor = "multi_thread")]
async fn the_operations_of_later_steps_are_switched_off() {
    let world = World::empty().await;
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    for name in LATER {
        let case = cases
            .iter()
            .find(|c| c["operation"] == name && c.get("answer").is_some())
            .unwrap();
        let operation = Operation::find(OPERATIONS, name).unwrap();
        let access = operation.access.first().unwrap();
        let mut ask = kit_contract::testing::Ask::by(operation, access);
        if name == "RotateKey" {
            ask = ask.showing(&[kit_contract::Approval::ApprovePlus]);
        }
        let done = world.ask(&ask, name, 1, case["request"].clone()).await;
        assert_eq!(done, Err("WLT-0013".to_owned()), "{name}");
    }
}

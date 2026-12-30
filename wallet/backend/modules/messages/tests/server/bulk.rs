// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Campaigns: two persons, a trial first, a stop at once, and nobody without consent.

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Approval, Caller, Code, Declared, Token, UuidText};
use kit_ids::PartyId;
use messages::{
    ApproveCampaignRequest, GetCampaignRequest, MessageApi, MessageCampaign, MessageCampaignState,
    MessageChannel::Sms, MessageCriterion, MessageTopic, PrepareCampaignRequest, StartTrialRequest,
    StopCampaignRequest, op,
};

use crate::prefs::Refused;
use crate::world::{World, rule};

fn staff<O: Declared>() -> Admitted<O> {
    let access = &O::OPERATION.access[0];
    let ask = Ask::by(O::OPERATION, access);
    assert_eq!(ask.caller(), Caller::Staff);
    Admitted::check(&ask.call().unwrap()).unwrap()
}

/// Runs one writing operation in its transaction.
macro_rules! write {
    ($world:expr, $method:ident, $admitted:expr, $request:expr) => {{
        let held = $admitted;
        let (module, admitted) = (&$world.module, &held);
        let request = $request;
        let mut context = $world.context();
        let cause = kit_db::Cause::operation("message.PrepareCampaign");
        context
            .transaction_boxed(cause, |tx| {
                let request = request.clone();
                Box::pin(
                    async move { module.$method(tx, admitted, request).await.map_err(Refused) },
                )
            })
            .await
            .map(|answer| answer.campaign)
            .map_err(|Refused(refused)| format!("{refused:?}"))
    }};
}

async fn work(world: &World) -> usize {
    let wait = "UPDATE message.campaign SET taken_at = now() - interval '1 second'";
    world.by_hand(wait).unwrap();
    let mut context = world.context();
    world.module.work_campaigns(&mut context).await.unwrap()
}

async fn get(world: &World, id: &UuidText) -> MessageCampaign {
    let request = GetCampaignRequest {
        campaign_id: id.clone(),
    };
    let mut context = world.context();
    let admitted = staff();
    let module = &world.module;
    let found = module.get_campaign(&mut context, &admitted, request).await;
    found.unwrap().campaign
}

/// A campaign of 200 persons, of whom every second one gave consent, with its trial done.
async fn tried(world: &World) -> (MessageCampaign, Vec<PartyId>) {
    world.book.add("none", {
        let mut offer = rule("summer", MessageTopic::Offers, &[Sms]);
        offer.placeholders = vec![];
        offer
    });
    world.book.text_of("summer", Sms, "en", "News for you.");
    world
        .book
        .text_of("summer", messages::MessageChannel::Inbox, "en", "News.");
    let mut parties = Vec::new();
    for number in 0..200 {
        let party = world.person().await;
        if number % 2 == 0 {
            world.change(party, |reach| reach.marketing = true);
        }
        parties.push(party);
    }
    world.audience.0.lock().unwrap().clone_from(&parties);
    let request = PrepareCampaignRequest {
        template_key: Code::parse("summer").unwrap(),
        criteria: vec![MessageCriterion {
            name: Code::parse("segment").unwrap(),
            value: Code::parse("all").unwrap(),
        }],
        rate: None,
        start_at: None,
    };
    let draft = write!(
        world,
        prepare_campaign,
        staff::<op::PrepareCampaign>(),
        request
    )
    .unwrap();
    assert_eq!(draft.state, MessageCampaignState::Draft);
    // Nobody knows yet how many it reaches and what it costs.
    let early = StartTrialRequest {
        campaign_id: draft.id.clone(),
    };
    let early = write!(world, start_trial, staff::<op::StartTrial>(), early).unwrap_err();
    assert!(early.contains("WLT-2259"), "{early}");
    assert_eq!(work(world).await, 0);
    let estimated = get(world, &draft.id).await;
    assert_eq!(estimated.estimate, 200);
    assert_eq!(estimated.cost_estimate.minor_units(), 200 * 20);
    assert_eq!(world.count("message"), "0");
    let request = StartTrialRequest {
        campaign_id: draft.id.clone(),
    };
    write!(world, start_trial, staff::<op::StartTrial>(), request).unwrap();
    assert_eq!(world.count("recipient WHERE trial"), "2");
    assert_eq!(work(world).await, 2);
    assert_eq!(work(world).await, 0, "only the trial goes before approval");
    (get(world, &draft.id).await, parties)
}

fn approval(campaign: &MessageCampaign, etag: Token) -> ApproveCampaignRequest {
    ApproveCampaignRequest {
        campaign_id: campaign.id.clone(),
        etag,
    }
}

// Verifies: MSG-060, MSG-061, MSG-062, MSG-063.
// Example: MSG-061/a.
// Example: MSG-063/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_campaign_needs_a_second_person_and_stops_at_once() {
    let world = World::new().await;
    let (campaign, _) = tried(&world).await;
    assert_eq!(campaign.state, MessageCampaignState::Trial);
    // Changed after it was seen: an old version is not approved.
    let approver = |ask: Ask| Admitted::check(&ask.call().unwrap()).unwrap();
    let again = || -> Admitted<op::ApproveCampaign> {
        let ask = Ask::new(op::ApproveCampaign::OPERATION, Caller::Staff).unwrap();
        let ask = ask.showing(&[Approval::FourEyes, Approval::Permission]);
        approver(ask.another())
    };
    let stale = approval(&campaign, Token::parse("1").unwrap());
    let refused = write!(world, approve_campaign, again(), stale).unwrap_err();
    assert!(refused.contains("CHANGED_MEANWHILE"), "{refused}");
    // The person who prepared it.
    let own = Ask::new(op::ApproveCampaign::OPERATION, Caller::Staff).unwrap();
    let own = approver(own.showing(&[Approval::FourEyes, Approval::Permission]));
    let request = approval(&campaign, campaign.etag.clone());
    let refused = write!(world, approve_campaign, own, request.clone()).unwrap_err();
    assert!(refused.contains("NOT_ALLOWED"), "{refused}");
    for change in [
        "UPDATE message.campaign SET rate = 500",
        "UPDATE message.campaign SET approved_by = created_by, state = 'approved'",
        "UPDATE message.campaign SET state = 'running'",
    ] {
        assert!(world.by_hand(change).is_err(), "{change}");
    }
    let released = write!(world, approve_campaign, again(), request).unwrap();
    assert_eq!(released.state, MessageCampaignState::Approved);
    let extra_row = "INSERT INTO message.recipient (campaign_id, party_id) \
                 SELECT id, gen_random_uuid() FROM message.campaign";
    assert!(world.by_hand(extra_row).is_err());
    // The default rate is 20 a second.
    assert_eq!(work(&world).await, 20);
    let stop = StopCampaignRequest {
        campaign_id: campaign.id.clone(),
        reason_code: Code::parse("wrong_text").unwrap(),
    };
    let before = world.providers[1].sent();
    let final_campaign = write!(world, stop_campaign, staff::<op::StopCampaign>(), stop).unwrap();
    assert_eq!(final_campaign.state, MessageCampaignState::Stopped);
    world.deliver().await;
    assert_eq!(work(&world).await, 0);
    assert_eq!(world.providers[1].sent(), before);
    let report = get(&world, &campaign.id).await.total;
    assert_eq!(report.sent, u64::try_from(before).unwrap());
    assert!(report.skipped >= 178, "{report:?}");
}

// Verifies: MSG-041, MSG-064.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_without_consent_gets_it_and_too_many_failures_pause_it() {
    let world = World::new().await;
    let (campaign, parties) = tried(&world).await;
    let second = Ask::new(op::ApproveCampaign::OPERATION, Caller::Staff).unwrap();
    let second = second.showing(&[Approval::FourEyes, Approval::Permission]);
    let second: Admitted<op::ApproveCampaign> =
        Admitted::check(&second.another().call().unwrap()).unwrap();
    let request = approval(&campaign, campaign.etag.clone());
    write!(world, approve_campaign, second, request).unwrap();
    assert_eq!(work(&world).await, 20);
    let consenting: Vec<String> = parties
        .iter()
        .step_by(2)
        .map(|p| format!("'{}'", crate::texts::uuid(*p)))
        .collect();
    let without = format!("message WHERE party_id NOT IN ({})", consenting.join(","));
    assert_eq!(world.count(&without), "0");
    for _ in 0..30 {
        let refused = Some(messages::Answer::Refused);
        for line in &world.providers[1..] {
            line.sends.lock().unwrap().push_back(refused.clone());
        }
    }
    world.deliver().await;
    let now = get(&world, &campaign.id).await;
    assert_eq!(now.state, MessageCampaignState::Paused);
}

// Verifies: MSG-063, MSG-016.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_reaches_the_call_under_way_and_nothing_follows_it() {
    let world = World::new().await;
    let (campaign, _) = tried(&world).await;
    let second = Ask::new(op::ApproveCampaign::OPERATION, Caller::Staff).unwrap();
    let second = second.showing(&[Approval::FourEyes, Approval::Permission]);
    let second: Admitted<op::ApproveCampaign> =
        Admitted::check(&second.another().call().unwrap()).unwrap();
    let request = approval(&campaign, campaign.etag.clone());
    write!(world, approve_campaign, second, request).unwrap();
    assert_eq!(work(&world).await, 20);
    let sent = || (world.providers[1].sent(), world.providers[2].sent());
    let (first, other) = sent();
    // The provider gives no answer, and the stop arrives while it is being waited for.
    world.providers[1].sends.lock().unwrap().push_back(None);
    let stop = StopCampaignRequest {
        campaign_id: campaign.id.clone(),
        reason_code: Code::parse("wrong_text").unwrap(),
    };
    let mut context = world.context();
    let stopping = async {
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        write!(world, stop_campaign, staff::<op::StopCampaign>(), stop).unwrap();
    };
    let (handed, ()) = tokio::join!(world.module.deliver_next(&mut context), stopping);
    handed.unwrap();
    for _ in 0..4 {
        world.pass_time();
        world.deliver().await;
    }
    assert_eq!(sent(), (first.saturating_add(1), other));
    assert_eq!(
        world.count("delivery WHERE state = 'failed' AND reason = 'unclear'"),
        "1"
    );
    assert_eq!(world.count("delivery WHERE state = 'queued'"), "0");
}

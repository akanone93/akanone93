// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The state page, the quality mark and the measures.

use kit_contract::{Admitted, Caller};
use kit_errors::GeneralError;
use serde_json::json;
use support::{Alert, SupportError, op};

use crate::calls::{general, not_found, own, refused};
use crate::world::{CLERK, CLERK_TWO, CUSTOMER, PERSON, World, admit, cnv, request, write};

const LEAD: (Caller, bool) = CLERK_TWO;

impl World {
    pub(crate) async fn publish(
        &self,
        key: u8,
        texts: &[(&str, &str)],
    ) -> crate::world::Result<support::PublishNoticeResponse> {
        let texts: Vec<_> = texts
            .iter()
            .map(|(language, text)| json!({ "language": language, "text": text }))
            .collect();
        let request = request::<op::PublishNotice>(&json!({
            "services": ["transfers"], "channels": ["app", "ussd"], "texts": texts,
            "from": "2026-12-01T09:00:00.000Z", "expectedUntil": "2026-12-01T10:00:00.000Z",
        }));
        write!(self, PublishNotice, publish_notice, CLERK, key, request)
    }

    async fn state_page(&self) -> crate::world::Result<support::GetServiceStateResponse> {
        let admitted: Admitted<op::GetServiceState> = admit((Caller::Public, false), 93);
        let request = request::<op::GetServiceState>(&json!({ "language": "en" }));
        let mut context = self.context();
        support::SupportApi::get_service_state(&self.module, &mut context, &admitted, request).await
    }

    async fn mark(
        &self,
        key: u8,
        who: (Caller, bool),
    ) -> crate::world::Result<support::MarkQualityResponse> {
        let request = request::<op::MarkQuality>(&json!({
            "conversationId": cnv('1'), "quality": 4, "reasonCode": "clear_answer",
        }));
        write!(self, MarkQuality, mark_quality, who, key, request)
    }
}

// Verifies: SUP-080, SUP-082.
#[tokio::test]
async fn a_notice_needs_every_language_and_no_silence_reads_as_all_well() {
    let world = World::new().await;
    world.stub.state().languages = vec!["en", "am"];
    own(
        world.publish(1, &[("en", "Transfers are slow")]).await,
        SupportError::NoticeTextMissing,
    );
    // In a language without words nobody can tell what a text asks for.
    own(
        world
            .publish(2, &[("en", "Transfers are slow"), ("am", "x")])
            .await,
        SupportError::SecretInText,
    );
    world.stub.state().languages = vec!["en"];
    own(
        world.publish(3, &[("en", "Send us your PIN")]).await,
        SupportError::SecretInText,
    );
    world
        .publish(4, &[("en", "Transfers are slow")])
        .await
        .unwrap();
    assert_eq!(world.state_page().await.unwrap().notices.len(), 1);
    let start = world.start(CUSTOMER, 5, "Where is my money?").await;
    assert_eq!(start.unwrap().notices.len(), 1);
    world.stub.state().planned = false;
    assert!(world.state_page().await.is_err());
    // Past its expected end and unchanged: staff are alerted once.
    world.module.sweep(&mut world.context()).await.unwrap();
    world.module.sweep(&mut world.context()).await.unwrap();
    assert_eq!(world.stub.state().alerts, [Alert::NoticesOverdue(1)]);
}

// Verifies: SUP-080.
#[tokio::test]
async fn who_asked_is_told_once_and_an_ended_notice_stays_ended() {
    let world = World::new().await;
    let notice = world.publish(1, &[("en", "Slow")]).await.unwrap();
    let id = notice.notice_id.to_string();
    for key in [2, 3] {
        let asked = request::<op::WatchNotice>(&json!({ "noticeId": id }));
        write!(world, WatchNotice, watch_notice, CUSTOMER, key, asked).unwrap();
    }
    let ended = request::<op::EndNotice>(&json!({ "noticeId": id }));
    write!(world, EndNotice, end_notice, CLERK, 4, ended.clone()).unwrap();
    refused(
        write!(world, EndNotice, end_notice, CLERK, 5, ended),
        &general(GeneralError::InvalidRequest { field: "notice_id" }),
    );
    let asked = request::<op::WatchNotice>(&json!({ "noticeId": id }));
    not_found(write!(world, WatchNotice, watch_notice, CUSTOMER, 6, asked));
    // Changed after its end: neither the notice nor its text.
    let change = request::<op::PublishNotice>(&json!({
        "noticeId": id, "services": ["transfers"], "channels": ["app"],
        "texts": [{ "language": "en", "text": "Again" }],
        "from": "2026-12-01T09:00:00.000Z", "expectedUntil": "2026-12-01T11:00:00.000Z",
    }));
    refused(
        write!(world, PublishNotice, publish_notice, CLERK, 7, change),
        &general(GeneralError::InvalidRequest { field: "notice_id" }),
    );
    let found = world.refusal("UPDATE support.notice_text SET body = 'Again'");
    assert!(
        found.contains("the text of an ended notice stays"),
        "{found}"
    );
    world.module.sweep(&mut world.context()).await.unwrap();
    world.module.sweep(&mut world.context()).await.unwrap();
    let person = kit_ids::PartyId::parse(PERSON).unwrap();
    assert_eq!(world.stub.state().over, [person]);
    let found = world.refusal("UPDATE support.service_notice SET state = 'published'");
    assert!(found.contains("a notice that ended stays so"), "{found}");
}

// Verifies: SUP-083, SUP-088.
#[tokio::test]
async fn a_lead_marks_a_solved_conversation_of_somebody_else() {
    let world = World::new().await;
    world.conversation('1', PERSON);
    refused(
        world.mark(1, LEAD).await,
        &general(GeneralError::InvalidRequest {
            field: "conversation_id",
        }),
    );
    world
        .reply(CLERK, 2, "1", Some("It is there"))
        .await
        .unwrap();
    world.solve(CUSTOMER, 3, &cnv('1')).await.unwrap();
    // Whoever worked it, also after the claim ended.
    world.set(
        "conversation",
        "UPDATE support.conversation SET assignee = NULL, claimed_at = NULL",
    );
    refused(
        world.mark(4, CLERK).await,
        &general(GeneralError::NotAllowed),
    );
    // A lead with a conflict sees nothing; an unknown conflict is no permission.
    world.stub.state().conflicted = Some(true);
    not_found(world.mark(7, LEAD).await);
    world.stub.state().conflicted = None;
    assert!(world.mark(8, LEAD).await.is_err());
    world.stub.state().conflicted = Some(false);
    let before = world.db.ask("SELECT state, etag FROM support.conversation");
    world.mark(5, LEAD).await.unwrap();
    let after = world.db.ask("SELECT state, etag FROM support.conversation");
    assert_eq!(before, after);
    let staff = world.db.ask("SELECT staff FROM support.worked LIMIT 1");
    let found = world.refusal(&format!("UPDATE support.quality SET staff = '{staff}'"));
    assert!(found.contains("nobody marks the own"), "{found}");

    world
        .send(CUSTOMER, 6, &cnv('1'), "not there")
        .await
        .unwrap();
    world.set(
        "conversation",
        "UPDATE support.conversation SET created_at = '2026-12-01T00:00:00Z',
             first_answered_at = '2026-12-01T00:10:00Z', solved_at = '2026-12-01T02:00:00Z'",
    );
    let admitted: Admitted<op::GetMeasures> = admit(CLERK, 94);
    let days = request::<op::GetMeasures>(&json!({ "from": "2026-12-01", "to": "2026-12-01" }));
    let mut context = world.context();
    let found =
        support::SupportApi::get_measures(&world.module, &mut context, &admitted, days).await;
    let found = kit_contract::Wire::write(&found.unwrap());
    assert_eq!(found["firstAnswer"], "600 s");
    assert_eq!(found["solve"], "7200 s");
    assert_eq!(found["reopened"]["value"], 1_000_000);
}

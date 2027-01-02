// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Alpha has a schedule pay Beta by its mandate.

use std::sync::atomic::Ordering;

use aws_lc_rs::digest::{SHA256, digest};
use kit_contract::{
    Admitted, Approved, Base64, Caller, Channel, Confirmation, ConfirmationMethod, Declared, Hash,
    Principal, Strength, Token, Wire,
};
use kit_contract::{Assurance, Call, Device, Session};
use kit_ids::{ApprovalId, MandateId, SystemClock, SystemRandom};
use movement::{MovementAmountMode, MovementApi, MovementEndpoint, MovementEndpointKind};
use movement::{MovementMandateUse, QuoteRequest};
use serde_json::{Value, json};
use transfers::{TransferApi, op};

use crate::stage::{Stage, money, read};
use crate::world::{code, deadline, hex};

impl Stage {
    /// The value of a row that the app showed for the newest quote.
    fn row(&self, key: &str) -> String {
        let content = self.last_quote().content.unwrap();
        let shown: Value = content.write();
        let rows = shown["rows"].as_array().unwrap();
        let row = rows.iter().find(|row| row["key"] == key).unwrap();
        row["value"].as_str().unwrap().to_owned()
    }

    /// Alpha confirms this content with their phone, as a customer does for a mandate.
    fn confirming<O: Declared>(&self, content: &str) -> Admitted<O> {
        let thumbprint = Hash::parse(&hex(&[7; 32])).unwrap();
        let session = Session::proven(self.alpha.session, self.alpha.party, thumbprint);
        let hash = hex(digest(&SHA256, content.as_bytes()).as_ref());
        let id = ApprovalId::new(&SystemClock, &SystemRandom);
        #[expect(
            clippy::disallowed_methods,
            reason = "the test stands for the request layer"
        )]
        let approved = Approved::proven(
            id,
            Strength::Approve,
            code("mandate"),
            Hash::parse(&hash).unwrap(),
        );
        let principal = Principal::person(
            self.world.cell,
            Channel::App,
            Caller::Customer,
            session,
            Some(approved),
        )
        .unwrap()
        .on_device(Device {
            id: self.alpha.device,
            assurance: Assurance::Al3,
        });
        let call = Call::new(principal, deadline()).with_key(self.world.key());
        Admitted::check(&call.with_features([O::OPERATION.feature])).unwrap()
    }

    fn today(&self, date: &str) {
        date.clone_into(&mut self.foreign.0.lock().unwrap());
    }

    async fn runs(&self) {
        let mut ctx = self.own.context("transfers", "stf_1");
        let ran = self.module.run_schedules(&mut ctx, 100).await;
        ran.map_err(|e| format!("{e:?}")).expect("run_schedules");
        self.carry().await;
    }
}

fn confirmation(content: &str) -> Confirmation {
    let base64 = |bytes: &[u8]| Base64::parse(&payment::text::encode(bytes)).unwrap();
    Confirmation {
        method: ConfirmationMethod::Signature,
        content: base64(content.as_bytes()),
        shown: base64(b"{}"),
        challenge: base64(&[1; 32]),
        signature: None,
        key: Token::parse("key").unwrap(),
        device: Token::parse("device").unwrap(),
        pin_proof: None,
    }
}

// Verifies: TRF-040 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_schedule_pays_twice_by_its_mandate_and_never_above_it() {
    let stage = Stage::new().await;
    // One payment that the customer confirms: it shows the account and the name of Beta.
    Box::pin(stage.paid(1000)).await;
    let fee_and_amount = stage.last_quote().total.minor_units();
    let (account, name) = (stage.row("to_account"), stage.row("to_name"));
    let name = name.replace('"', "\\\"");
    let mut ctx = stage.own.context("transfers", "stf_1");
    let save = json!({"receiver": {"phone": stage.beta.number}});
    let asked = stage.asked::<op::AddPayee>(&stage.alpha);
    let saved = stage.module.add_payee(&mut ctx, &asked, read(&save)).await;
    let saved = saved.map(|s| s.write()).map_err(|e| format!("{e:?}"));
    let payee = saved.expect("AddPayee")["payee"]["id"].clone();

    let id = MandateId::new(&SystemClock, &SystemRandom);
    let content = format!(
        "{{\"act\":\"mandate\",\"ref\":\"{id}\",\"rows\":[\
         {{\"key\":\"to_account\",\"type\":\"account\",\"value\":\"{account}\"}},\
         {{\"key\":\"to_name\",\"type\":\"name\",\"value\":\"{name}\"}},\
         {{\"key\":\"most\",\"type\":\"amount\",\"value\":\"10.00 ETB\"}},\
         {{\"key\":\"schedule\",\"type\":\"schedule\",\"value\":\"daily;-;-\"}}],\
         \"until\":\"2030-01-01T00:00:00.000Z\",\"v\":\"1\"}}"
    );
    *stage.mandate.lock().unwrap() = Some((id, confirmation(&content)));
    stage.today("2027-03-01");
    let ask = json!({
        "source": {"walletId": stage.alpha.wallet.to_string()},
        "payeeId": payee,
        "amount": money(1000),
        "frequency": "TRANSFER_FREQUENCY_DAILY",
        "startDate": "2027-03-01",
        "nonBusinessDay": "TRANSFER_DAY_RULE_AFTER",
    });
    let asked = stage.confirming::<op::CreateSchedule>(&content);
    let made = stage
        .module
        .create_schedule(&mut ctx, &asked, read(&ask))
        .await;
    made.map_err(|e| format!("{e:?}")).expect("CreateSchedule");

    let start = 10_000 - fee_and_amount;
    stage.runs().await;
    // A second job on the same day pays nothing more.
    stage.runs().await;
    let once = stage.alpha.available(&stage.world).await;
    assert!(once <= start - 1000, "the first run did not pay");
    stage.holds(once, 2000).await;
    stage.today("2027-03-02");
    stage.world.ahead.0.fetch_add(1, Ordering::SeqCst);
    stage.runs().await;
    let twice = stage.alpha.available(&stage.world).await;
    assert_eq!(start - once, once - twice);
    stage.holds(twice, 3000).await;

    // A module that takes this one over asks for more than was confirmed: refused.
    let endpoint = |wallet: String| MovementEndpoint {
        kind: MovementEndpointKind::Wallet,
        reference: Some(kit_contract::EntityRef::parse(&wallet).unwrap()),
        account_id: None,
        account_code: None,
    };
    let request = QuoteRequest {
        movement_type: code("p2p_transfer"),
        source: endpoint(stage.alpha.wallet.to_string()),
        destination: endpoint(stage.beta.wallet.to_string()),
        amount_mode: MovementAmountMode::Send,
        amount: kit_money::Money::new(crate::world::etb(), 1001),
        parts: Vec::new(),
        structured_reference: None,
        second_person: None,
        counter: None,
        counter_receiver: None,
        service_step: false,
        parent_id: None,
        relation: None,
        mandate: Some(MovementMandateUse {
            mandate_id: id,
            execution: 3,
            order: None,
        }),
    };
    let module = kit_contract::Module::Transfers;
    let principal = Principal::module(stage.world.cell, module, module.purposes()[0]).unwrap();
    let call = Call::new(principal, deadline()).with_key(stage.world.key());
    let asked = Admitted::<movement::op::Quote>::check(&call).unwrap();
    let mut engine = stage.world.context(&stage.world.engine_db, "movement");
    let above = MovementApi::quote(&stage.world.engine, &mut engine, &asked, request).await;
    let above = format!("{above:?}");
    assert!(
        above.starts_with("Err") && above.contains("MANDATE_NOT_VALID"),
        "{above}"
    );
    stage.holds(twice, 3000).await;
}

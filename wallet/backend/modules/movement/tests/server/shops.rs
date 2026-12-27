// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Payments to merchants and their refunds (movement.md §15.4).

use crate::outside::rules_giving;
use crate::reversal::{by_hand, reverse};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};

use kit_contract::EntityRef;
use kit_db::{DbError, Tx, Work};
use kit_ids::{MerchantId, MovementId};
use movement::{
    Fault, Merchant, MerchantAccount, Merchants, Movement, MovementAmountMode, MovementEndpoint,
    MovementEndpointKind, MovementError, MovementQuote, MovementRelation, MovementState,
    QuoteRequest, op,
};

use crate::world::{Person, World, code, key, money};

#[derive(Default)]
struct Shops(Mutex<BTreeMap<[u8; 16], Merchant>>);

impl Merchants for Shops {
    fn merchant<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        merchant: MerchantId,
    ) -> Work<'t, Option<Merchant>, DbError> {
        let found = self.0.lock().unwrap().get(&merchant.to_bytes()).copied();
        Box::pin(async move { Ok(found) })
    }
}

pub(crate) fn uuid_of(id: MovementId) -> String {
    let mut text = String::new();
    for byte in id.to_bytes() {
        write!(text, "{byte:02x}").unwrap();
    }
    text
}

struct Bench {
    world: World,
    shops: Arc<Shops>,
}

fn endpoint(kind: MovementEndpointKind, reference: Option<String>) -> MovementEndpoint {
    MovementEndpoint {
        kind,
        reference: reference.map(|text| EntityRef::parse(&text).unwrap()),
        account_id: None,
        account_code: None,
    }
}

impl Bench {
    async fn merchant(&self) -> (MerchantId, Person) {
        let mut owner = self.world.person(0).await;
        let id = MerchantId::new(&*self.world.clock, &*self.world.random);
        let kind = wallets::WalletKind::Merchant;
        let purpose = wallets::WalletPurpose::Main;
        let currency = money(0).currency();
        owner.wallet = self
            .world
            .wallet_of(owner.party, &id.to_string(), kind, purpose, currency)
            .await;
        let merchant = Merchant {
            merchant: id,
            party: owner.party,
            active: true,
            account: MerchantAccount::Wallet,
            wallet: owner.wallet,
        };
        self.shops.0.lock().unwrap().insert(id.to_bytes(), merchant);
        (id, owner)
    }

    async fn quote(&self, who: &Person, request: QuoteRequest) -> Result<MovementQuote, Fault> {
        let number = key(self.world.next());
        let admitted = self.world.admitted::<op::Quote>(who, None, number).unwrap();
        let engine = &self.world.engine;
        let context = &mut self.world.context();
        Ok(engine.quote(context, &admitted, request).await?.quote)
    }

    fn payment(who: &Person, merchant: MerchantId, units: i64) -> QuoteRequest {
        QuoteRequest {
            movement_type: code("merchant_payment"),
            source: endpoint(MovementEndpointKind::Wallet, Some(who.wallet.to_string())),
            destination: endpoint(MovementEndpointKind::Merchant, Some(merchant.to_string())),
            amount_mode: MovementAmountMode::Send,
            amount: money(units),
            parts: Vec::new(),
            structured_reference: None,
            second_person: None,
            service_step: false,
            parent_id: None,
            relation: None,
            mandate: None,
        }
    }

    fn refund(shop: &Person, original: MovementId, units: i64) -> QuoteRequest {
        QuoteRequest {
            movement_type: code("refund"),
            source: endpoint(MovementEndpointKind::Wallet, Some(shop.wallet.to_string())),
            destination: endpoint(MovementEndpointKind::Wallet, None),
            parent_id: Some(original),
            relation: Some(MovementRelation::Refunds),
            ..Self::payment(
                shop,
                MerchantId::from_bytes(original.to_bytes()).unwrap(),
                units,
            )
        }
    }

    async fn send(&self, who: &Person, request: QuoteRequest) -> Result<Movement, Fault> {
        let quote = self.quote(who, request).await?;
        self.world
            .submit(who, &quote, key(self.world.next()), false)
            .await
    }
}

// Verifies: MOV-044.
// Example: MOV-044/a.
#[tokio::test]
async fn a_payment_and_its_refunds_in_parts_never_above_what_the_merchant_got() {
    let (mut world, shops) = (World::new().await, Arc::new(Shops::default()));
    world.engine = world.engine.with_merchants(shops.clone());
    world
        .outside
        .refund_period
        .lock()
        .unwrap()
        .replace(86_400_000);
    let bench = Bench { world, shops };
    let payer = bench.world.person(100_000).await;
    let (id, shop) = bench.merchant().await;

    let paid = bench
        .send(&payer, Bench::payment(&payer, id, 10_000))
        .await
        .unwrap();
    assert_eq!(paid.state, MovementState::Completed);
    let got = bench.world.available(shop.wallet).await;
    assert_eq!(got, paid.received.minor_units());
    assert!(got < 10_000);
    assert_eq!(bench.world.available(payer.wallet).await, 90_000);

    let other = bench.merchant().await.1;
    let stranger = bench
        .quote(&other, Bench::refund(&other, paid.movement_id, 100))
        .await;
    assert!(matches!(
        stranger,
        Err(Fault::Refused(MovementError::DestinationNotUsable))
    ));

    let first = bench
        .quote(&shop, Bench::refund(&shop, paid.movement_id, 4_000))
        .await
        .unwrap();
    // A quote made before the first refund is stored is refused when it no longer fits.
    let late = bench
        .quote(&shop, Bench::refund(&shop, paid.movement_id, got))
        .await
        .unwrap();
    let number = key(bench.world.next());
    let back = bench
        .world
        .submit(&shop, &first, number.clone(), false)
        .await
        .unwrap();
    assert_eq!(back.state, MovementState::Completed);
    let again = bench
        .world
        .submit(&shop, &first, number, false)
        .await
        .unwrap();
    assert_eq!(again.movement_id, back.movement_id);
    // The charges of 575 go back with the first part, as the rule of the payment says.
    assert_eq!(back.received, money(4_575));
    assert_eq!(crate::reversal::linked(&bench.world), "1");
    assert_eq!(bench.world.available(payer.wallet).await, 94_575);
    assert_eq!(bench.world.available(shop.wallet).await, got - 4_000);

    bench.world.fund(shop.wallet, 50_000).await;
    let above = bench
        .world
        .submit(&shop, &late, key(bench.world.next()), false)
        .await;
    let largest = money(got - 4_000);
    assert!(matches!(
        above,
        Err(Fault::Refused(MovementError::RefundExceedsPayment { largest: l })) if l == largest
    ));
    let too_much = bench
        .quote(&shop, Bench::refund(&shop, paid.movement_id, got - 3_999))
        .await;
    assert!(matches!(
        too_much,
        Err(Fault::Refused(MovementError::RefundExceedsPayment { .. }))
    ));
    bench
        .send(&shop, Bench::refund(&shop, paid.movement_id, got - 4_000))
        .await
        .unwrap();
    // All of the payment is back, the charges with the first part.
    assert_eq!(bench.world.available(payer.wallet).await, 90_575 + got);

    // The module cannot write the sum row or a merchant of a quote itself.
    let forged = format!(
        "SELECT movement.put_shop('{}', gen_random_uuid(), '2200', NULL, NULL)",
        uuid_of(back.movement_id)
    );
    for statement in [
        "UPDATE movement.given_back SET given = 0",
        "UPDATE movement.shop_quote SET account = '2210'",
        forged.as_str(),
    ] {
        let as_role = bench
            .world
            .db
            .psql("postgres", &["SET ROLE movement_write", statement]);
        assert!(as_role.is_err(), "{statement}");
    }

    let gone = *bench.shops.0.lock().unwrap().get(&id.to_bytes()).unwrap();
    let stopped = Merchant {
        active: false,
        ..gone
    };
    bench.shops.0.lock().unwrap().insert(id.to_bytes(), stopped);
    let refused = bench.quote(&payer, Bench::payment(&payer, id, 100)).await;
    assert!(matches!(
        refused,
        Err(Fault::Refused(MovementError::DestinationNotUsable))
    ));
}

// Verifies: MOV-044.
#[tokio::test]
async fn a_refund_takes_the_unsettled_money_first_and_the_wallet_for_the_rest() {
    let (mut world, shops) = (World::new().await, Arc::new(Shops::default()));
    world.engine = world.engine.with_merchants(shops.clone());
    world
        .outside
        .refund_period
        .lock()
        .unwrap()
        .replace(86_400_000);
    let bench = Bench { world, shops };
    let payer = bench.world.person(100_000).await;
    let (id, shop) = bench.merchant().await;
    let first = bench
        .send(&payer, Bench::payment(&payer, id, 10_000))
        .await
        .unwrap();
    bench
        .shops
        .0
        .lock()
        .unwrap()
        .get_mut(&id.to_bytes())
        .unwrap()
        .account = MerchantAccount::Unsettled;
    let request = ledger::OpenAccountRequest {
        code: code("2210"),
        currency: money(0).currency(),
        owner_ref: Some(EntityRef::parse(&id.to_string()).unwrap()),
        policy: None,
        overdraft_limit: None,
        busy: false,
    };
    let cause = kit_db::Cause::operation("merchants.Test");
    let mut context = bench.world.context();
    let opened = context.transaction(cause, async |tx| {
        bench.world.ledger.open_account(tx, &request).await
    });
    opened.await.unwrap();
    let second = bench
        .send(&payer, Bench::payment(&payer, id, 3_000))
        .await
        .unwrap();
    let (held, waiting) = (first.received.minor_units(), second.received.minor_units());
    assert_eq!(bench.world.available(shop.wallet).await, held);

    bench
        .send(
            &shop,
            Bench::refund(&shop, first.movement_id, waiting + 500),
        )
        .await
        .unwrap();
    assert_eq!(bench.world.available(shop.wallet).await, held - 500);
    assert_eq!(
        bench.world.available(payer.wallet).await,
        87_575 + waiting + 500
    );
}

// Verifies: MOV-044.
#[tokio::test]
async fn charges_go_back_with_refunds_and_reversals_as_the_rule_of_the_payment_says() {
    use pricing_limits::GiveBack;
    // The rule, and what goes back of the charges of 575 with 40 %, 20 % and the rest.
    let cases = [
        (GiveBack::Full, [575, 0, 0]),
        (GiveBack::Proportion, [230, 115, 230]),
        (GiveBack::None, [0, 0, 0]),
    ];
    for (rule, back) in cases {
        let (mut world, shops) = (World::new().await, Arc::new(Shops::default()));
        world.engine = world.engine.with_merchants(shops.clone());
        let [paying, _] = rules_giving(500, 100_000_000, None, rule);
        let mut rules = world.outside.rules.lock().unwrap();
        rules.insert("merchant_payment", paying);
        drop(rules);
        world
            .outside
            .refund_period
            .lock()
            .unwrap()
            .replace(86_400_000);
        let bench = Bench { world, shops };
        let payer = bench.world.person(10_000).await;
        let (id, shop) = bench.merchant().await;
        let payment = Bench::payment(&payer, id, 10_000);
        let paid = bench.send(&payer, payment).await.unwrap().movement_id;

        let refund = Bench::refund(&shop, paid, 3_770);
        let refunded = bench.send(&shop, refund).await.unwrap();
        assert_eq!(refunded.received, money(3_770 + back[0]));
        // A part of the merchant payment, then the rest of it.
        let part = reverse(&bench.world, paid, true, 940, Some(1_885))
            .await
            .unwrap();
        assert_eq!(part.movement.received, money(1_885 + back[1]));
        let rest = reverse(&bench.world, paid, true, 941, None).await.unwrap();
        assert_eq!(rest.movement.received, money(3_770 + back[2]));
        let all = 9_425 + back.iter().sum::<i64>();
        assert_eq!(bench.world.available(payer.wallet).await, all);
        assert_eq!(bench.world.available(shop.wallet).await, 0);
    }
}

// Verifies: MOV-044.
#[tokio::test]
async fn plain_sql_of_the_module_changes_no_fee_rule_and_no_refund() {
    let (mut world, shops) = (World::new().await, Arc::new(Shops::default()));
    world.engine = world.engine.with_merchants(shops.clone());
    world
        .outside
        .refund_period
        .lock()
        .unwrap()
        .replace(86_400_000);
    let bench = Bench { world, shops };
    let payer = bench.world.person(10_000).await;
    let (id, shop) = bench.merchant().await;
    let payment = Bench::payment(&payer, id, 10_000);
    let paid = bench.send(&payer, payment).await.unwrap().movement_id;
    bench.world.engine.stop_at(1);
    let refund = Bench::refund(&shop, paid, 1_000);
    let stopped = bench.send(&shop, refund).await;
    bench.world.engine.stop_at(0);
    assert!(stopped.is_err(), "{stopped:?}");

    let used = format!(
        "(SELECT quote_id FROM movement.movement WHERE id = '{}')",
        uuid_of(paid)
    );
    let again =
        format!("INSERT INTO movement.quote_give_back (quote_id, rule) SELECT {used}, 'full'");
    let cases = [
        (again, "the quote is used"),
        (
            "UPDATE movement.quote_give_back SET rule = 'none'".to_owned(),
            "denied",
        ),
        (
            "UPDATE movement.shop_quote SET fee_back = 0".to_owned(),
            "denied",
        ),
        (
            "UPDATE movement.movement SET state = 'checking', etag = etag + 1 WHERE movement_type = 'refund'; \
             UPDATE movement.movement SET state = 'authorised', etag = etag + 1 WHERE movement_type = 'refund'; \
             UPDATE movement.movement SET state = 'completed', final_ms = created_ms, etag = etag + 1 \
             WHERE movement_type = 'refund'"
                .to_owned(),
            "refund",
        ),
        (
            "SELECT ledger.post(gen_random_uuid(), '{}', gen_random_uuid(), NULL, NULL, NULL, \
             0, 0, '{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}')"
                .to_owned(),
            "denied",
        ),
    ];
    for (statement, with) in cases {
        let answer = by_hand(&bench.world, true, &[&statement]);
        // The role may not write the state; for every other writer the booking is asked for.
        let answer = if with == "refund" {
            assert!(answer.unwrap_err().contains("denied"));
            by_hand(&bench.world, false, &[&statement])
        } else {
            answer
        };
        let message = answer.unwrap_err();
        assert!(message.contains(with), "{with}: {message}");
    }
}

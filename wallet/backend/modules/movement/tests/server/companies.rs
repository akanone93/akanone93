// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What several persons of a company confirm: mandates (MOV-056) and containers, whose items
//! are paid one by one (MOV-080, MOV-081).

use kit_contract::{
    ActingFor, Admitted, Approved, Assurance, Base64, Call, Caller, Channel, Confirmation,
    ConfirmationMethod, Declared, Device, EntityRef, Hash, Language, Module, PersonalText,
    Principal, Session, Strength, Token,
};
use kit_errors::GeneralError;
use kit_ids::{ApprovalId, BulkFileId, CellId, Instant, MandateId};
use movement::{
    CancelRequest, ContainerLeaf, DecideApprovalRequest, Fault, GetContainerRequest,
    GetContainerResponse, MovementApi, MovementContainer, MovementContent, MovementContentRow,
    MovementDecision, MovementEvidence, MovementEvidenceMethod, MovementItem, MovementMandate,
    MovementMandateState, MovementMandateTerms, MovementRelation, MovementRhythm,
    MovementSecondPerson, MovementShown, MovementState, MovementWaiting, PutMandateRequest,
    SubmitContainerRequest, container_tree, op,
};

use crate::mandates::{endpoint, module};
use crate::outside::Signature;
use crate::pins::encode;
use crate::world::{CELL, Person, World, code, key, money};

pub(crate) const UNTIL: &str = "2026-03-10T12:00:00.000Z";

/// A company with its wallet and three users, who may confirm for it.
pub(crate) struct Firm {
    pub(crate) company: Person,
    pub(crate) users: Vec<Person>,
}

impl Firm {
    /// From now on the first user is enough alone.
    pub(crate) fn alone(self, world: &World) -> Self {
        let pair = (self.company.party, self.users[0].party);
        world.outside.alone.lock().unwrap().insert(pair);
        self
    }
}

pub(crate) async fn firm(world: &World, units: i64) -> Firm {
    let company = world.person(units).await;
    let mut users = Vec::new();
    for _ in 0..3 {
        let user = world.person(0).await;
        let pair = (company.party, user.party);
        world.outside.guardians.lock().unwrap().insert(pair);
        users.push(user);
    }
    Firm { company, users }
}

pub(crate) fn sha(world: &World, content: &str) -> Hash {
    let hash = world.db.ask(&format!(
        "SELECT encode(sha256(convert_to('{}', 'UTF8')), 'hex')",
        content.replace('\'', "''")
    ));
    Hash::parse(hash.trim()).unwrap()
}

/// This user signs this content with a key of their own; the evidence names the key.
pub(crate) fn sign(
    world: &World,
    user: &Person,
    act: &str,
    content: &str,
    strength: Strength,
) -> MovementEvidence {
    let id = ApprovalId::new(&*world.clock, &*world.random);
    #[expect(
        clippy::disallowed_methods,
        reason = "the test stands for the request layer"
    )]
    let approved = Approved::proven(id, strength, code(act), sha(world, content));
    let name = format!("key-{}-{}", user.party, world.next());
    let signature = Signature {
        party: user.party,
        content: content.to_owned(),
        approved,
        thumb: sha(world, &name),
    };
    let signed = &world.outside.signed;
    signed.lock().unwrap().insert(name.clone(), signature);
    evidence(act, "suppliers march", &name)
}

pub(crate) fn evidence(act: &str, file: &str, key: &str) -> MovementEvidence {
    let hash = |pair: &str| Hash::parse(&pair.repeat(32)).unwrap();
    MovementEvidence {
        method: MovementEvidenceMethod::Signature,
        content: MovementContent {
            v: code("1"),
            act: code(act),
            rows: vec![MovementContentRow {
                key: code("file"),
                r#type: code("text"),
                value: PersonalText::new(file.to_owned()),
            }],
            r#ref: EntityRef::parse("blk_01jv000000e00800000000000c").unwrap(),
            hash: None,
            until: Instant::parse(UNTIL).unwrap(),
            r#for: None,
        },
        shown: MovementShown {
            release: hash("11"),
            language: Language::parse("en").unwrap(),
            lines: hash("22"),
        },
        challenge: Base64::parse(&encode(&[1; 32])).unwrap(),
        signature: Some(Base64::parse(&encode(&[2; 64])).unwrap()),
        key: Some(Token::parse(key).unwrap()),
        device: None,
        pin_proof: None,
        to_name: None,
    }
}

/// A user of the company in its portal, who acts for it.
pub(crate) fn acting<O: Declared>(world: &World, company: &Person, user: &Person) -> Admitted<O> {
    #[expect(
        clippy::disallowed_methods,
        reason = "the test stands for the request layer"
    )]
    let session = Session::proven(
        user.session,
        user.party,
        Hash::parse(&"ab".repeat(32)).unwrap(),
    );
    let rights: Vec<_> = O::OPERATION.of_others().map(code).collect();
    let company = EntityRef::parse(&company.party.to_string()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "the test stands for the request layer"
    )]
    let whom = ActingFor::proven(company, rights);
    let cell = CellId::parse(CELL).unwrap();
    let principal = Principal::person(cell, Channel::App, Caller::Business, session, None)
        .unwrap()
        .on_device(Device {
            id: user.device,
            assurance: Assurance::Al3,
        })
        .acting(whom);
    let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
    Admitted::check(&Call::new(principal, deadline).with_key(key(world.next()))).unwrap()
}

/// A file on its way to the engine, with its items and the content that its persons sign.
#[derive(Clone)]
pub(crate) struct File {
    pub(crate) request: SubmitContainerRequest,
    pub(crate) content: String,
}

/// The file with one item for each receiver and amount.
pub(crate) fn file(world: &World, firm: &Firm, to: &[(&Person, i64)]) -> File {
    let id = BulkFileId::new(&*world.clock, &*world.random);
    let mut leaves = Vec::new();
    let mut items = Vec::new();
    for (n, (person, units)) in (1_u32..).zip(to) {
        let facts = world.outside.wallets.lock().unwrap()[&person.wallet.to_bytes()].clone();
        let salt = encode(&[u8::try_from(n % 250).unwrap(); 16]);
        let leaf = ContainerLeaf {
            n,
            amount: u64::try_from(*units).unwrap(),
            currency: "ETB",
            to: &format!("number:{}", facts.number),
            name: &facts.name,
            salt: &salt,
        };
        leaves.push(leaf.bytes().unwrap());
        items.push(MovementItem {
            number: n,
            movement_type: code("p2p_transfer"),
            destination: endpoint(person),
            amount: money(*units),
            to_name: PersonalText::new(facts.name.clone()),
            salt: Base64::parse(&salt).unwrap(),
            structured_reference: Some(code(&format!("INV-{n}"))),
        });
    }
    let (root, _) = container_tree(&leaves).unwrap();
    let total: i64 = to.iter().map(|(_, units)| units).sum();
    let content = format!(
        "{{\"act\":\"payment_file\",\"for\":\"{}\",\"hash\":\"{}\",\"ref\":\"{id}\",\"rows\":[\
         {{\"key\":\"count\",\"type\":\"number\",\"value\":\"{}\"}},\
         {{\"key\":\"total\",\"type\":\"amount\",\"value\":\"{} ETB\"}},\
         {{\"key\":\"file\",\"type\":\"text\",\"value\":\"suppliers march\"}}],\
         \"until\":\"{UNTIL}\",\"v\":\"1\"}}",
        firm.company.party,
        proofs::Word::write(&root),
        items.len(),
        money(total).to_decimal_text(),
    );
    let hex = root.as_bytes().iter().map(|byte| format!("{byte:02x}"));
    let request = SubmitContainerRequest {
        container_id: id,
        source: endpoint(&firm.company),
        total: money(total),
        root: Hash::parse(&hex.collect::<String>()).unwrap(),
        items,
        evidence: Vec::new(),
    };
    File { request, content }
}

/// The file with the confirmations of these users.
pub(crate) fn signed(world: &World, mut file: File, by: &[&Person]) -> SubmitContainerRequest {
    let sign = |user: &&Person| {
        let strength = Strength::ApprovePlus;
        sign(world, user, "payment_file", &file.content, strength)
    };
    file.request.evidence = by.iter().map(sign).collect();
    file.request
}

pub(crate) async fn submit(
    world: &World,
    request: SubmitContainerRequest,
) -> Result<MovementContainer, Fault> {
    let admitted = module::<op::SubmitContainer>(world, Module::Business, None);
    let answer = world
        .engine
        .submit_container(&mut world.context(), &admitted, request)
        .await?;
    Ok(answer.container)
}

pub(crate) async fn run(world: &World) {
    world
        .engine
        .resume(&mut world.context(), i64::MAX / 2, 10)
        .await
        .unwrap();
}

pub(crate) async fn seen(world: &World, id: BulkFileId) -> GetContainerResponse {
    let admitted = module::<op::GetContainer>(world, Module::Business, None);
    let request = GetContainerRequest {
        container_id: id,
        after: None,
    };
    world
        .engine
        .get_container(&mut world.context(), &admitted, request)
        .await
        .unwrap()
}

pub(crate) fn sums(container: &MovementContainer) -> Vec<(MovementState, u32, i64)> {
    let items = container.items.iter();
    items
        .map(|sum| (sum.state, sum.count, sum.sum.minor_units()))
        .collect()
}

/// The content of a mandate for the company, as its persons sign it.
pub(crate) fn mandate_content(
    world: &World,
    id: MandateId,
    firm: &Firm,
    to: &Person,
    most: i64,
) -> String {
    let text = crate::mandates::content(world, id, to, most);
    let company = format!(
        "{{\"act\":\"mandate\",\"for\":\"{}\",\"ref\"",
        firm.company.party
    );
    text.replace("{\"act\":\"mandate\",\"ref\"", &company)
}

/// How a mandate of a company is asked for.
pub(crate) struct Wanted<'a> {
    pub(crate) id: MandateId,
    pub(crate) to: &'a Person,
    pub(crate) others: Option<(u32, &'a str)>,
    pub(crate) further: Vec<MovementEvidence>,
}

pub(crate) async fn put(
    world: &World,
    firm: &Firm,
    wanted: Wanted<'_>,
) -> Result<MovementMandate, Fault> {
    let text = mandate_content(world, wanted.id, firm, wanted.to, 5_000);
    let base64 = |bytes: &[u8]| Base64::parse(&encode(bytes)).unwrap();
    let first = &firm.users[0];
    let request = PutMandateRequest {
        mandate_id: wanted.id,
        party_id: first.party,
        acting_for: Some(EntityRef::parse(&firm.company.party.to_string()).unwrap()),
        terms: MovementMandateTerms {
            destination: endpoint(wanted.to),
            most: money(5_000),
            rhythm: MovementRhythm::Weekly,
            executions: None,
            last_day: None,
            program: None,
        },
        confirmation: Confirmation {
            method: ConfirmationMethod::Signature,
            content: base64(text.as_bytes()),
            shown: base64(b"{}"),
            challenge: base64(&[1; 32]),
            signature: None,
            key: Token::parse(&format!("key-{}", first.party)).unwrap(),
            device: Token::parse("device").unwrap(),
            pin_proof: None,
        },
        further_evidence: wanted.further,
        second_person: wanted
            .others
            .map(|(approvers, set_by)| MovementSecondPerson {
                rule: code("rule_two"),
                approvers,
                set_by: code(set_by),
            }),
        replaces: None,
    };
    let admitted = module::<op::PutMandate>(world, Module::Transfers, Some((first, &text)));
    let answer = world
        .engine
        .put_mandate(&mut world.context(), &admitted, request)
        .await?;
    Ok(answer.mandate)
}

pub(crate) async fn decide(
    world: &World,
    by: Module,
    id: MandateId,
    decision: MovementDecision,
    evidence: Vec<MovementEvidence>,
) -> Result<MovementMandate, Fault> {
    let admitted = module::<op::DecideApproval>(world, by, None);
    let request = DecideApprovalRequest {
        waiting: MovementWaiting::MandateId(id),
        decision,
        evidence,
        wallet_id: None,
    };
    let answer = world
        .engine
        .decide_approval(&mut world.context(), &admitted, request)
        .await?;
    Ok(answer.mandate.unwrap())
}

// Verifies: MOV-080, MOV-081 (I). Example: MOV-080/a (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_confirmed_file_pays_each_item_once_and_says_where_each_stands() {
    let world = World::new().await;
    let firm = firm(&world, 1_000_000).await;
    let to = [world.person(0).await, world.person(0).await];
    // Two equal lines are two payments.
    let file = file(
        &world,
        &firm,
        &[(&to[0], 1_000), (&to[1], 2_000), (&to[0], 1_000)],
    );
    // Both sides of the check read the same content.
    assert!(proofs::Content::read(file.content.as_bytes()).is_ok());
    let request = signed(&world, file, &[&firm.users[0], &firm.users[1]]);
    let id = request.container_id;
    let container = submit(&world, request.clone()).await.unwrap();
    assert_eq!(container.state, MovementState::Authorised);
    assert_eq!((container.count, container.total), (3, money(4_000)));
    assert_eq!(sums(&container), [(MovementState::Received, 3, 4_000)]);
    // A repeat keeps nothing again.
    assert_eq!(submit(&world, request.clone()).await.unwrap(), container);
    run(&world).await;
    run(&world).await;
    let now = seen(&world, id).await;
    assert_eq!(now.container.state, MovementState::Completed);
    assert_eq!(sums(&now.container), [(MovementState::Completed, 3, 4_000)]);
    assert_eq!(world.available(to[0].wallet).await, 2_000);
    assert_eq!(world.available(to[1].wallet).await, 2_000);
    // Each item has its own fee of 5.00 and the tax on it.
    let left = 1_000_000 - 4_000 - 3 * 575;
    assert_eq!(world.available(firm.company.wallet).await, left);
    assert_eq!(world.count("movement.movement"), "4");
    let lines: Vec<_> = now
        .lines
        .iter()
        .map(|line| (line.number, line.state))
        .collect();
    let done = MovementState::Completed;
    assert_eq!(lines, [(1, done), (2, done), (3, done)]);
    // An item names its container and the persons who confirmed it, never the company.
    let item = now.lines[0].movement_id.unwrap();
    let asked = movement::GetRequest { movement_id: item };
    let own = world.admitted::<op::Get>(&firm.company, None, key(world.next()));
    let mut ctx = world.context();
    let answer = MovementApi::get(&world.engine, &mut ctx, &own.unwrap(), asked).await;
    let movement = answer.unwrap().details.movement;
    assert_eq!(movement.parent_id, Some(container.movement_id));
    assert_eq!(movement.relation, Some(MovementRelation::ItemOf));
    let who = world.db.ask(&format!(
        "SELECT count(*) FROM movement.confirmer AS c JOIN movement.item_run AS r \
         ON r.movement_id = c.movement_id WHERE r.n = 1 AND c.party IN ('{}', '{}')",
        firm.users[0].party, firm.users[1].party
    ));
    assert_eq!(who.trim(), "2");
    assert_eq!(submit(&world, request).await.unwrap(), now.container);
}

// Verifies: MOV-081 (I, E).
#[tokio::test(flavor = "multi_thread")]
async fn an_item_that_cannot_be_paid_leaves_the_others_alone() {
    let world = World::new().await;
    let firm = firm(&world, 10_000).await.alone(&world);
    let to = [
        world.person(0).await,
        world.person(0).await,
        world.person(0).await,
        world.person(0).await,
    ];
    // The second gets another name, the third closes, and the money ends before the fourth.
    let file = file(
        &world,
        &firm,
        &[
            (&to[0], 1_000),
            (&to[1], 1_000),
            (&to[2], 1_000),
            (&to[3], 9_000),
        ],
    );
    let id = file.request.container_id;
    submit(&world, signed(&world, file, &[&firm.users[0]]))
        .await
        .unwrap();
    {
        let mut wallets = world.outside.wallets.lock().unwrap();
        let facts = wallets.get_mut(&to[1].wallet.to_bytes()).unwrap();
        facts.name = "Somebody Else".to_owned();
        wallets.remove(&to[2].wallet.to_bytes());
    }
    run(&world).await;
    let now = seen(&world, id).await;
    let lines: Vec<_> = now
        .lines
        .iter()
        .map(|line| {
            let reason = line.reason.as_ref().map(kit_contract::Code::as_str);
            (line.state, reason, line.movement_id.is_some())
        })
        .collect();
    let refused = MovementState::Refused;
    assert_eq!(
        lines,
        [
            (MovementState::Completed, None, true),
            (refused, Some("WLT-1114"), false),
            (refused, Some("WLT-1106"), false),
            (refused, Some("WLT-1003"), false),
        ]
    );
    assert_eq!(now.container.state, MovementState::Completed);
    assert_eq!(
        sums(&now.container),
        [(MovementState::Completed, 1, 1_000), (refused, 3, 11_000)]
    );
    world.consistent();
}

// Verifies: MOV-080 (I, E).
#[tokio::test(flavor = "multi_thread")]
async fn a_company_stops_what_has_not_begun() {
    let world = World::new().await;
    let firm = firm(&world, 1_000_000).await.alone(&world);
    let to = world.person(0).await;
    let stop = async |container: &MovementContainer, company: &Person| {
        let request = CancelRequest {
            movement_id: container.movement_id,
            reason_code: None,
            stop_id: None,
        };
        let admitted = acting::<op::Cancel>(&world, company, &firm.users[2]);
        let mut ctx = world.context();
        world.engine.cancel(&mut ctx, &admitted, request).await
    };
    let first = file(&world, &firm, &[(&to, 1_000), (&to, 2_000)]);
    let request = signed(&world, first, &[&firm.users[0]]);
    let container = submit(&world, request).await.unwrap();
    // Another company learns nothing and stops nothing.
    let stranger = stop(&container, &to).await;
    assert!(matches!(
        stranger,
        Err(Fault::General(GeneralError::NotFound))
    ));
    let answer = stop(&container, &firm.company).await.unwrap();
    assert_eq!(answer.movement.state, MovementState::Cancelled);
    run(&world).await;
    let now = seen(&world, container.container_id).await.container;
    assert_eq!(sums(&now), [(MovementState::Cancelled, 2, 3_000)]);
    // What was sent stays; there is nothing to stop any more.
    let second = file(&world, &firm, &[(&to, 1_000)]);
    let request = signed(&world, second, &[&firm.users[0]]);
    let container = submit(&world, request).await.unwrap();
    run(&world).await;
    let answer = stop(&container, &firm.company).await.unwrap();
    assert_eq!(answer.movement.state, MovementState::Completed);
    assert_eq!(world.available(to.wallet).await, 1_000);
}

// Verifies: MOV-080, MOV-081 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_every_step_pays_no_item_twice_and_loses_none() {
    let world = World::new().await;
    let firm = firm(&world, 10_000_000).await;
    let to = world.person(0).await;
    let mut paid = 0;
    for nth in 1.. {
        let one = file(&world, &firm, &[(&to, 1_000), (&to, 1_000)]);
        let request = signed(&world, one, &[&firm.users[0], &firm.users[1]]);
        let id = request.container_id;
        world.engine.stop_at(nth);
        let first = submit(&world, request.clone()).await;
        let mut ctx = world.context();
        let ran = world.engine.resume(&mut ctx, i64::MAX / 2, 10).await;
        world.engine.stop_at(0);
        submit(&world, request).await.unwrap();
        run(&world).await;
        run(&world).await;
        paid += 2_000;
        let now = seen(&world, id).await.container;
        assert_eq!(
            sums(&now),
            [(MovementState::Completed, 2, 2_000)],
            "step {nth}"
        );
        assert_eq!(now.state, MovementState::Completed, "step {nth}");
        assert_eq!(world.available(to.wallet).await, paid, "step {nth}");
        if first.is_ok() && ran.is_ok() {
            assert!(nth > 6, "{nth}");
            break;
        }
    }
    world.consistent();
}

// Verifies: MOV-056 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_mandate_of_a_company_waits_for_as_many_as_its_rule_asks() {
    let world = World::new().await;
    let firm = firm(&world, 1_000_000).await;
    let to = world.person(0).await;
    let id = MandateId::new(&*world.clock, &*world.random);
    let wanted = Wanted {
        id,
        to: &to,
        others: Some((2, "business")),
        further: Vec::new(),
    };
    let mandate = put(&world, &firm, wanted).await.unwrap();
    assert_eq!(mandate.state, MovementMandateState::Waiting);
    assert_eq!(mandate.party_id, firm.users[0].party);
    let company = mandate.acting_for.as_ref().unwrap().to_string();
    assert_eq!(company, firm.company.party.to_string());
    let used = crate::mandates::quote(&world, (id, 1), (&firm.company, &to), 5_000).await;
    assert!(used.is_err(), "it pays nothing while it waits");
    let content = mandate_content(&world, id, &firm, &to, 5_000);
    assert!(proofs::Content::read(content.as_bytes()).is_ok());
    let sign = |user: &Person| sign(&world, user, "mandate", &content, Strength::Approve);
    // While the guard does not answer it stays waiting, and a repeat goes on.
    let both = vec![sign(&firm.users[1]), sign(&firm.users[2])];
    let down = &world.outside.guard_down;
    down.store(true, std::sync::atomic::Ordering::SeqCst);
    let approve = MovementDecision::Approve;
    let first = decide(&world, Module::Business, id, approve, both.clone()).await;
    assert_eq!(first.unwrap().state, MovementMandateState::Waiting);
    down.store(false, std::sync::atomic::Ordering::SeqCst);
    let again = decide(&world, Module::Business, id, approve, both).await;
    assert_eq!(again.unwrap().state, MovementMandateState::Active);
    assert_eq!(*world.outside.entered.lock().unwrap(), [(id, 2)]);
    // Its executions need no further approval, and the persons count as who confirmed.
    let quote = crate::mandates::quote(&world, (id, 1), (&firm.company, &to), 5_000)
        .await
        .unwrap();
    let paid = crate::mandates::pay(&world, (id, 1), &quote).await.unwrap();
    assert_eq!(paid.state, MovementState::Completed);
    assert_eq!(world.available(to.wallet).await, 5_000);
    let who = "movement.confirmer";
    assert_eq!(world.count(who), "3");
    // One of them is blocked: the mandate pays nothing any more.
    world
        .outside
        .end_of(movement::Gone::Person(firm.users[2].party));
    let quote = crate::mandates::quote(&world, (id, 2), (&firm.company, &to), 5_000).await;
    if let Ok(quote) = quote {
        let paid = crate::mandates::pay(&world, (id, 2), &quote).await;
        assert!(!matches!(paid, Ok(m) if m.state == MovementState::Completed));
    }
    assert_eq!(world.available(to.wallet).await, 5_000);
}

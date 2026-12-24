// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Samples of the statements about money, and one place that visits the samples of every type.
//! Together they hold every code of every enumeration.

use proofs::{
    Amount, Balance, CardAsk, CardSeen, Closed as _, Connector, Cover, Covered, DebitSeen, Exit,
    Gate, GateAnswer, GateResult, Hash, HoldSeen, InboundSeen, Instant, Instruction, Match,
    OutcomeSeen, PayeeSeen, Permit, PersonSeen, PersonWay, ProofClass, Root, Seen, SeenResult,
    Witness,
};

use super::judge::Judged;
use super::meaning::code;
use super::{ENDS, MADE, person, staff_keys, stops, w};

pub const PERMIT_ID: &str = "prm_01jv0000000000000000000000";
pub const INSTRUCTION_ID: &str = "itr_01jv0000000000000000000000";

pub fn permit() -> Permit {
    Permit {
        instruction: Hash::of(b"instruction"),
        request_key: w("key-1"),
        connector: Some(w("switch-1")),
        op: Some(w("transfer")),
        amount: Amount::new(50_000).unwrap(),
        currency: w("ETB"),
        to_hash: Hash::of(b"phone:+251911223344"),
    }
}

pub fn instruction() -> Instruction {
    Instruction {
        movement: w("mov_01jv0000000000000000000000"),
        act: w("send"),
        exit: Exit::Network,
        connector: Some(w("switch-1")),
        op: Some(w("transfer")),
        request_key: w("key-1"),
        amount: Amount::new(50_000).unwrap(),
        currency: w("ETB"),
        from: w("lac_01jv0000000000000000000000"),
        to: w("phone:+251911223344"),
        payer: w("pty_01jv0000000000000000000000"),
        class: ProofClass::Person,
        not_after: w(ENDS),
    }
}

pub fn cash() -> Instruction {
    Instruction {
        exit: Exit::Cash,
        connector: None,
        op: None,
        ..instruction()
    }
}

pub fn gate() -> Gate {
    Gate {
        result: GateResult::Answered(GateAnswer {
            answer_hash: Hash::of(b"answer"),
            status: w("accepted"),
            answered_at: w("2026-12-22T09:15:04.119Z"),
        }),
        instruction: Hash::of(b"instruction"),
        permit: Hash::of(b"permit"),
        request_hash: Hash::of(b"request"),
        sent_at: w("2026-12-22T09:15:03.500Z"),
    }
}

pub fn cover() -> Cover {
    let covered = |last: char, available| Covered {
        account: w(&format!("lac_01jv000000000000000000000{last}")),
        owner: w("pty_01jv0000000000000000000000"),
        currency: w("ETB"),
        available: Balance::new(available).unwrap(),
        last_line: 7,
    };
    Cover {
        n: 0,
        permits: 41,
        accounts: vec![covered('0', 0), covered('1', i64::MAX.unsigned_abs())],
    }
}

/// Gets the samples of every type.
pub trait Visitor {
    fn visit<T: Judged>(&mut self, name: &str, jti: &str, body: T);
}

pub fn every_type(visitor: &mut impl Visitor) {
    visitor.visit("permit", PERMIT_ID, permit());
    let without = Permit {
        connector: None,
        op: None,
        ..permit()
    };
    visitor.visit("permit for cash", PERMIT_ID, without);
    every_instruction(visitor);
    visitor.visit("gate", "gate-1", gate());
    let silent = Gate {
        result: GateResult::NoAnswer,
        ..gate()
    };
    visitor.visit("gate without an answer", "gate-1", silent);
    every_seen(visitor);
    visitor.visit("cover", "cover-1", cover());
    let root = Root {
        chain: w("ledger"),
        n: 41,
        count: 7,
        head: Hash::of(b"head"),
        prev: Hash::of(b"prev"),
    };
    let witness = Witness {
        chain: root.chain.clone(),
        n: root.n,
        count: root.count,
        head: root.head,
        prev: root.prev,
    };
    visitor.visit("root", "root-1", root);
    visitor.visit("witness", "witness-1", witness);
    stops::every_stop(visitor);
    person::every_person(visitor);
    staff_keys::every_list(visitor);
}

fn every_instruction(visitor: &mut impl Visitor) {
    for (exit, class) in Exit::ALL.iter().cycle().zip(ProofClass::ALL) {
        let right = if *exit == Exit::Cash {
            Instruction {
                payer: w("ins_01jv0000000000000000000000"),
                ..cash()
            }
        } else {
            Instruction {
                exit: *exit,
                ..instruction()
            }
        };
        let name = format!("instruction for {}, class {}", code(exit), code(class));
        let class = *class;
        visitor.visit(&name, INSTRUCTION_ID, Instruction { class, ..right });
    }
    let approval = Instruction {
        movement: w("apr_01jv0000000000000000000000"),
        act: w("online_approval"),
        exit: Exit::Card,
        class: ProofClass::Card,
        ..instruction()
    };
    visitor.visit("instruction for an approval", INSTRUCTION_ID, approval);
}

fn inbound() -> Seen {
    Seen::Inbound(InboundSeen {
        amount: Amount::new(1).unwrap(),
        currency: w("KWD"),
        to: w("number:471930582684"),
        from_hash: Hash::of(b"from"),
        network_time: w("2026-12-22T09:15:03.000Z"),
    })
}

pub fn payee() -> PayeeSeen {
    PayeeSeen {
        to_hash: Hash::of(b"to"),
        name_hash: Hash::of(b"name"),
        matched: Match::NotChecked,
    }
}

pub fn connector(seen: Seen) -> Connector {
    Connector {
        connector: w("switch-1"),
        external_ref: w("ext-1"),
        raw_hash: Hash::of(b"message"),
        seen,
    }
}

fn hold() -> Seen {
    Seen::Hold(HoldSeen {
        account: w("account-1"),
        movement: w("mov_01jv0000000000000000000000"),
        amount: Amount::new(2).unwrap(),
        currency: w("KWD"),
        until: w(ENDS),
    })
}

pub fn debit() -> Seen {
    Seen::Debit(DebitSeen {
        payee: w("Water works"),
        payee_id_hash: Hash::of(b"payee"),
        mandate_ref: w("mandate-1"),
        account_hash: Hash::of(b"account"),
        amount: Amount::new(4_000).unwrap(),
        currency: w("USD"),
        day: w("2026-12-23"),
    })
}

fn card(asks: CardAsk) -> Seen {
    Seen::Card(CardSeen {
        asks,
        card: w("card-1"),
        amount: Amount::new(3).unwrap(),
        currency: w("KWD"),
        merchant_code: w("5411"),
        merchant_hash: Hash::of(b"shop"),
        entry: w("chip"),
    })
}

fn person_seen(way: PersonWay) -> PersonSeen {
    PersonSeen {
        subject: w("pty_01jv0000000000000000000000"),
        content: None,
        way,
        network_time: w("2026-12-22T09:15:03.000Z"),
    }
}

fn every_seen(visitor: &mut impl Visitor) {
    let network_time: Instant = w(MADE);
    let mut kinds = vec![
        ("inbound".to_owned(), inbound()),
        ("hold".to_owned(), hold()),
        ("debit".to_owned(), debit()),
    ];
    for matched in Match::ALL.iter().copied() {
        let seen = PayeeSeen { matched, ..payee() };
        kinds.push((format!("payee {}", code(matched)), Seen::Payee(seen)));
    }
    for result in SeenResult::ALL.iter().copied() {
        let seen = OutcomeSeen {
            instruction: Hash::of(b"instruction"),
            permit: Hash::of(b"permit"),
            result,
            network_time,
        };
        kinds.push((format!("outcome {}", code(result)), Seen::Outcome(seen)));
    }
    for asks in CardAsk::ALL.iter().copied() {
        kinds.push((format!("card {}", code(asks)), card(asks)));
    }
    for way in PersonWay::ALL.iter().copied() {
        let name = format!("person by {}", code(way));
        kinds.push((name, Seen::Person(person_seen(way))));
    }
    let recovery = PersonSeen {
        content: Some(Hash::of(b"recovery")),
        ..person_seen(PersonWay::Face)
    };
    kinds.push(("person for a recovery".to_owned(), Seen::Person(recovery)));
    for (name, seen) in kinds {
        visitor.visit(&format!("connector, {name}"), "seen-1", connector(seen));
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The keys of the test cell and the statements that engine, guard and program sign with them.

use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _};
use proofs::{
    Algorithm, Amount, Common, Connector, Draft, Env, Exit, Hash, Instruction, Key, Keys, Kind,
    OutcomeSeen, Permit, ProofClass, Restrict, Seen, SeenResult, Stop, StopAction,
};

use crate::world::{CELL, START, identity, word};

const ENGINE: u8 = 1;
const GUARD: u8 = 2;
const PROGRAM: u8 = 3;
const WATCH: u8 = 5;
/// A key that nobody knows.
pub(crate) const STRANGER: u8 = 4;

fn pair(seed: u8) -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap()
}

fn key<T: Kind>(seed: u8, part: &str) -> Key {
    Key::new::<T>(
        word(part),
        Algorithm::EdDsa,
        word(&identity(part)),
        word(CELL),
        Env::Test,
        pair(seed).public_key().as_ref(),
    )
    .unwrap()
}

pub(crate) fn keys() -> Keys {
    Keys::new(vec![
        key::<Instruction>(ENGINE, "engine"),
        key::<Permit>(GUARD, "guard"),
        key::<Connector>(PROGRAM, "program"),
        key::<Stop>(WATCH, "watch"),
    ])
    .unwrap()
}

fn signed<T: Kind>(seed: u8, part: &str, audience: &str, jti: &str, ends: i64, body: &T) -> String {
    let millis = |at: i64| proofs::Instant::from_millis(u64::try_from(at).unwrap()).unwrap();
    let common = Common {
        iss: word(&identity(part)),
        aud: vec![word(&identity(audience))],
        cell: word(CELL),
        env: Env::Test,
        iat: millis(START.min(ends - 1_000)),
        exp: millis(ends),
        jti: word(jti),
    };
    let draft = Draft::new(Algorithm::EdDsa, &word(part), &common, body).unwrap();
    let signature = pair(seed).sign(draft.bytes());
    draft.sign(signature.as_ref()).unwrap().as_str().to_owned()
}

/// One payment as engine and guard sign it. `n` makes its IDs its own.
#[derive(Clone, Copy)]
pub(crate) struct Payment<'a> {
    pub(crate) n: u8,
    pub(crate) request_key: &'a str,
    pub(crate) connector: &'a str,
    pub(crate) amount: u64,
    pub(crate) not_after: i64,
}

impl Payment<'_> {
    pub(crate) fn movement(&self) -> String {
        format!("mov_01m8qedc00e0080000000000{:02}", self.n)
    }

    pub(crate) fn instruction(&self) -> Instruction {
        Instruction {
            movement: word(&self.movement()),
            act: word("send"),
            exit: Exit::Network,
            connector: Some(word(self.connector)),
            op: Some(word("SendPayment")),
            request_key: word(self.request_key),
            amount: Amount::new(self.amount).unwrap(),
            currency: word("XAF"),
            from: word("lac_01jv0000000000000000000000"),
            to: word("phone:+251911223344"),
            payer: word("pty_01jv0000000000000000000000"),
            class: ProofClass::Person,
            not_after: proofs::Instant::from_millis(u64::try_from(self.not_after).unwrap())
                .unwrap(),
        }
    }

    /// The pair for another operation than the usual one.
    pub(crate) fn statements_as(&self, operation: &str) -> (String, String) {
        let mut instruction = self.instruction();
        instruction.op = Some(word(operation));
        let jti = format!("itr_01m8qedc00e0080000000000{:02}", self.n);
        let first = signed(
            ENGINE,
            "engine",
            "program",
            &jti,
            self.not_after,
            &instruction,
        );
        let permit = Permit {
            instruction: Hash::of(first.as_bytes()),
            request_key: instruction.request_key.clone(),
            connector: instruction.connector.clone(),
            op: instruction.op.clone(),
            amount: instruction.amount,
            currency: instruction.currency.clone(),
            to_hash: Hash::of(instruction.to.as_str().as_bytes()),
        };
        let jti = format!("prm_01m8qedc00e0080000000000{:02}", self.n);
        let second = signed(GUARD, "guard", "program", &jti, self.not_after, &permit);
        (first, second)
    }

    pub(crate) fn signed_instruction(&self, seed: u8) -> String {
        let jti = format!("itr_01m8qedc00e0080000000000{:02}", self.n);
        signed(
            seed,
            "engine",
            "program",
            &jti,
            self.not_after,
            &self.instruction(),
        )
    }

    /// The permit of the guard for the instruction of `of`.
    pub(crate) fn signed_permit(&self, seed: u8, of: &str) -> String {
        let instruction = self.instruction();
        let permit = Permit {
            instruction: Hash::of(of.as_bytes()),
            request_key: instruction.request_key.clone(),
            connector: instruction.connector.clone(),
            op: instruction.op.clone(),
            amount: instruction.amount,
            currency: instruction.currency.clone(),
            to_hash: Hash::of(instruction.to.as_str().as_bytes()),
        };
        let jti = format!("prm_01m8qedc00e0080000000000{:02}", self.n);
        signed(seed, "guard", "program", &jti, self.not_after, &permit)
    }

    /// Both, as they belong together.
    pub(crate) fn statements(&self) -> (String, String) {
        let instruction = self.signed_instruction(ENGINE);
        let permit = self.signed_permit(GUARD, &instruction);
        (instruction, permit)
    }
}

/// A stop order of the watch.
pub(crate) fn stop(n: u64, scope: &str) -> String {
    let body = Stop {
        n,
        action: StopAction::Restrict(Restrict {
            restriction: word("stop"),
            scope: word(scope),
            level: None,
        }),
        reason: word("suspected"),
        until: None,
    };
    let jti = format!("stp_01m8qedc00e0080000000000{n:02}");
    signed(WATCH, "watch", "connector", &jti, START + 86_000_000, &body)
}

/// A stop order that wants to lift a stop, with two staff signatures to come beside it.
pub(crate) fn lift(n: u64, scope: &str) -> String {
    let body = Stop {
        n,
        action: StopAction::Lift(proofs::UnprovenLift {
            scope: word(scope),
            level: None,
            needs: proofs::LiftProof::TwoStaff,
        }),
        reason: word("solved"),
        until: None,
    };
    let jti = format!("stp_01m8qedc00e0080000000000{n:02}");
    signed(WATCH, "watch", "connector", &jti, START + 86_000_000, &body)
}

/// The statement `outcome` of the program.
pub(crate) fn outcome(
    connector: &str,
    (instruction, permit): (&str, &str),
    result: SeenResult,
    external_ref: &str,
) -> String {
    let now = proofs::Instant::from_millis(u64::try_from(START).unwrap()).unwrap();
    let body = Connector {
        connector: word(connector),
        external_ref: word(external_ref),
        raw_hash: Hash::of(b"message"),
        seen: Seen::Outcome(OutcomeSeen {
            instruction: Hash::of(instruction.as_bytes()),
            permit: Hash::of(permit.as_bytes()),
            result,
            network_time: now,
        }),
    };
    let jti = format!(
        "evt_{}",
        Hash::of(format!("{instruction}{external_ref}").as_bytes()).as_bytes()[0]
    );
    signed(
        PROGRAM,
        "program",
        "engine",
        &jti,
        START + 80_000_000,
        &body,
    )
}

const REPORTS: u8 = 6;

/// The public key that signs conformance reports.
pub(crate) fn report_key() -> [u8; 32] {
    pair(REPORTS).public_key().as_ref().try_into().unwrap()
}

/// Signs a report as the build with this key does.
pub(crate) fn sign_report(report: &mut connectors::ConnectorReport, seed: u8) {
    let signature = pair(seed).sign(&connectors::report_content(report));
    let text = crate::calls::bytes_base64(signature.as_ref());
    report.signature = kit_contract::Base64::parse(&text).unwrap();
}

/// A suite that returns one report.
pub(crate) struct Suite(pub(crate) connectors::ConnectorReport);

impl connectors::Suite for Suite {
    fn run(
        &self,
        _: String,
        _: String,
    ) -> connectors::Later<'_, Option<connectors::ConnectorReport>> {
        let report = self.0.clone();
        Box::pin(async move { Some(report) })
    }
}

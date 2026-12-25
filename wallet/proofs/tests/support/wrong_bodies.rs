// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Statements whose signature fits and whose content does not. Each one is one change away from a
//! right one.

use proofs::{Object, Seen, Value};

use super::cases::Case;
use super::samples::{
    INSTRUCTION_ID, PERMIT_ID, connector, cover, debit, gate, instruction, payee, permit,
};
use super::stops::{STOP_ID, evidence_text, own_lift, stop, two_proofs};
use super::wrong_cases::payload_of;
use super::{AUDIENCE, ED25519, ENDS, Judged, TAP, TestKey, audience_of, common_of};

pub fn wrong_bodies() -> Vec<Case> {
    let mut all = payloads();
    all.extend(exits());
    all.extend(debits());
    all.extend(orders());
    all
}

/// Changes one place of the payload of a right statement and signs it again.
pub struct Changes {
    typ: &'static str,
    audience: &'static str,
    pub payload: String,
    pub cases: Vec<Case>,
}

impl Changes {
    pub fn of<T: Judged>(jti: &str, body: &T) -> Self {
        Self {
            typ: T::TYP,
            audience: audience_of::<T>(),
            payload: payload_of(ED25519.make(&common_of(jti, body), body).as_str()),
            cases: Vec::new(),
        }
    }

    pub fn change(mut self, name: &str, expect: &str, from: &str, to: &str) -> Self {
        let changed = self.payload.replacen(from, to, 1);
        assert_ne!(changed, self.payload, "{name}");
        self.cases.push(self.line(name, expect, &changed, &ED25519));
        self
    }

    pub fn line(&self, name: &str, expect: &str, payload: &str, key: &TestKey) -> Case {
        let text = key.sign_raw(&key.header(self.typ), payload);
        let audience = [("audience", self.audience)];
        let changed = audience.get(usize::from(self.audience == AUDIENCE)..);
        Case::new((name, self.typ, expect), &text, key, changed.unwrap())
    }
}

fn payloads() -> Vec<Case> {
    let both = format!(r#"["{TAP}","{AUDIENCE}"]"#);
    let one = format!("\"{AUDIENCE}\"");
    let mut changes = Changes::of(PERMIT_ID, &permit());
    let inside = changes.payload.trim_matches(['{', '}']).to_owned();
    let (first, rest) = inside.split_once(',').unwrap();
    let turned = changes.line(
        "members in another order",
        "form",
        &format!("{{{rest},{first}}}"),
        &ED25519,
    );
    let lists = changes
        .payload
        .replace(r#""switch-1""#, r#"["switch-1"]"#)
        .replace(r#""transfer""#, r#"["transfer"]"#);
    let lists = changes.line(
        "lists where optional texts belong",
        "content",
        &lists,
        &ED25519,
    );
    changes.cases.extend([turned, lists]);
    changes
        .change("white space", "form", "\":", "\": ")
        .change("a common member is missing", "form", r#""env":"live","#, "")
        .change("one audience as a text", "form", &both, &one)
        .change("a member is missing", "content", r#""amount":"50000","#, "")
        .change("a member is unknown", "content", "}", r#","zz":"1"}"#)
        .change(
            "an amount with a zero in front",
            "content",
            "50000",
            "050000",
        )
        .change("an amount of zero", "content", "50000", "0")
        .change(
            "an amount above a signed number of 64 bits",
            "content",
            "50000",
            "9223372036854775808",
        )
        .change(
            "a connector without operation",
            "content",
            r#""op":"transfer","#,
            "",
        )
        .change(
            "an operation without connector",
            "content",
            r#""connector":"switch-1","#,
            "",
        )
        .change(
            "a permit with an ID of another kind",
            "content",
            "prm_",
            "itr_",
        )
        .change(
            "the end before the start",
            "time",
            ENDS,
            "2026-12-21T09:15:04.120Z",
        )
        .change(
            "an end that no key lives to see",
            "time",
            ENDS,
            "9999-12-31T23:59:59.999Z",
        )
        .change("no milliseconds", "form", "04.120Z", "04Z")
        .cases
}

fn exits() -> Vec<Case> {
    let not_after = format!(r#""not_after":"{ENDS}""#);
    let earlier = r#""not_after":"2026-12-23T09:15:04.119Z""#;
    let mut all = Changes::of(INSTRUCTION_ID, &instruction())
        .change(
            "an instruction with an ID of another kind",
            "content",
            "itr_",
            "prm_",
        )
        .change(
            "cash with a connector",
            "content",
            r#""exit":"network""#,
            r#""exit":"cash""#,
        )
        .change(
            "an instruction without connector",
            "content",
            r#""connector":"switch-1","#,
            "",
        )
        .change(
            "an instruction without operation",
            "content",
            r#""op":"transfer","#,
            "",
        )
        .change(
            "an instruction that ends before its statement",
            "content",
            &not_after,
            earlier,
        )
        .change(
            "an instruction for an unknown entity",
            "content",
            "mov_",
            "qte_",
        )
        .change(
            "an approval where a movement belongs",
            "content",
            "mov_",
            "apr_",
        )
        .change(
            "a movement as an online approval",
            "content",
            r#""act":"send""#,
            r#""act":"online_approval""#,
        )
        .change(
            "an instruction to an unknown exit",
            "content",
            r#""network""#,
            r#""post""#,
        )
        .cases;
    all.extend(answers());
    all
}

/// What gate and connector have seen.
fn answers() -> Vec<Case> {
    let mut all = Changes::of("gate-1", &gate())
        .change(
            "an answer without its status",
            "content",
            r#","status":"accepted""#,
            "",
        )
        .change(
            "an answer without its hash",
            "content",
            r#""answer_hash":"#,
            r#""answer_hush":"#,
        )
        .change(
            "no answer with the members of one",
            "content",
            r#""answered""#,
            r#""no_answer""#,
        )
        .change(
            "an unknown result of a request",
            "content",
            r#""answered""#,
            r#""refused""#,
        )
        .change(
            "a gate without a result",
            "content",
            r#""result":"answered","#,
            "",
        )
        .cases;
    let payee = connector(Seen::Payee(payee()));
    all.extend(
        Changes::of("seen-1", &payee)
            .change(
                "a name check of another length than a day",
                "time",
                ENDS,
                "2026-12-23T09:15:04.119Z",
            )
            .change(
                "a connector statement of an unknown kind",
                "content",
                r#""payee""#,
                r#""payer""#,
            )
            .change(
                "a connector statement of another kind",
                "content",
                r#""payee""#,
                r#""inbound""#,
            )
            .change(
                "a name check with an unknown answer",
                "content",
                "not_checked",
                "perhaps",
            )
            .cases,
    );
    all
}

fn debits() -> Vec<Case> {
    let mandate = r#""mandate_ref":"mandate-1","#;
    Changes::of("seen-1", &connector(debit()))
        .change("a debit without a mandate", "content", mandate, "")
        .change(
            "a debit on a day that does not exist",
            "content",
            "2026-12-23\"",
            "2026-02-30\"",
        )
        .change(
            "a debit without the hash of the payee",
            "content",
            r#""payee_id_hash":"#,
            r#""payee_id":"#,
        )
        .cases
}

fn orders() -> Vec<Case> {
    let level = r#""level":"read_only","#;
    let cell = r#""scope":"cell""#;
    let mut all = Changes::of(STOP_ID, &stop())
        .change(
            "a stop with an ID of another kind",
            "content",
            "stp_",
            "prm_",
        )
        .change("a stop of the cell without level", "content", level, "")
        .change(
            "a level for a part of the cell",
            "content",
            cell,
            r#""scope":"exit:bank""#,
        )
        .change("an unknown level", "content", "read_only", "half")
        .change("an unknown action", "content", r#""stop""#, r#""pause""#)
        .change(
            "a stop of an unknown scope",
            "scope",
            cell,
            r#""scope":"region:north""#,
        )
        .change(
            "a stop of an unknown exit",
            "scope",
            cell,
            r#""scope":"exit:post""#,
        )
        .change(
            "a stop of an account that is none",
            "scope",
            cell,
            r#""scope":"account:7""#,
        )
        .change(
            "a number that is none",
            "content",
            r#""n":"41""#,
            r#""n":"x""#,
        )
        .change(
            "evidence beside a stop",
            "content",
            r#""exp":"#,
            r#""evidence":["x"],"exp":"#,
        )
        .cases;
    all.extend(proofs_of_a_person());
    let account = "lac_01jv0000000000000000000001";
    all.extend(
        Changes::of("cover-1", &cover())
            .change(
                "a cover with one account twice",
                "content",
                account,
                "lac_01jv0000000000000000000000",
            )
            .change(
                "a cover above a signed number of 64 bits",
                "content",
                "9223372036854775807",
                "9223372036854775808",
            )
            .change("a cover without the last line", "content", "/0/7", "/0")
            .cases,
    );
    all
}

/// Lifts with the evidence of the person.
fn proofs_of_a_person() -> Vec<Case> {
    let changes = Changes::of(STOP_ID, &own_lift(two_proofs()));
    let with = |name, evidence: Value| {
        let mut object = Object::read(changes.payload.as_bytes(), 8192).unwrap();
        object.take("evidence").unwrap();
        object.put("evidence", evidence).unwrap();
        changes.line(name, "content", &object.write(), &ED25519)
    };
    let [first, _] = [0, 1].map(|place| evidence_text(&two_proofs()[place]));
    let more = [
        with("a person with one proof", Value::List(vec![first.clone()])),
        with(
            "a person with one proof twice",
            Value::List(vec![first.clone(); 2]),
        ),
        with("evidence as a text", Value::Text(first)),
    ];
    let party = "party:pty_01jv0000000000000000000000";
    let challenge = r#"{\"challenge\""#;
    let further = r#"{\"a\":\"1\",\"challenge\""#;
    let (pin, signature) = (r#"\"pin\""#, r#"\"signature\""#);
    let mut all = changes
        .change(
            "evidence of a person for another reason",
            "content",
            "own_stop",
            "cover_missing",
        )
        .change(
            "evidence of a person for a connector",
            "content",
            party,
            "connector:switch-1",
        )
        .change(
            "evidence beside a restriction",
            "content",
            r#""lift""#,
            r#""stop""#,
        )
        .change(
            "evidence with an unknown member",
            "content",
            challenge,
            further,
        )
        .change("a signature with a PIN proof", "content", pin, signature)
        .cases;
    all.extend(more);
    all
}

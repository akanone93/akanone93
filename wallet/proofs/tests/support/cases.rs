// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One line of `statements.json`: a statement, what its receiver knows, and what must come out.

use std::collections::BTreeMap;

use proofs::{
    Algorithm, Connector, Cover, Draft, Expected, Gate, Hash, Instruction, Key, Keys, Kind, Object,
    Permit, PinProof, Root, Session, Software, StaffKeys, StaffSession, Statement, Stop, Tolerance,
    UssdInput, Value, Witness, Word as _,
};

use super::files::{joined, optional, outcome, parts, read, row, text};
use super::judge::{Judged, Register};
use super::meaning::{Meaning as _, assert_payload_says};
use super::samples::Visitor;
use super::{
    AUDIENCE, CELL, ED25519, ISSUER, MADE, P256, TestKey, audience_of, base64url, common_of,
    needs_two, unbase64url, unhex, w,
};

/// The members that every line has.
const FACTS: [&str; 16] = [
    "audience",
    "cell",
    "env",
    "expect",
    "issuer",
    "key_alg",
    "key_cell",
    "key_env",
    "key_iss",
    "key_kid",
    "key_public_of",
    "name",
    "now",
    "register",
    "tolerance_ms",
    "typ",
];

#[derive(Clone)]
pub struct Case {
    facts: BTreeMap<String, String>,
    /// The statement, or the number of letters `A` that stand for it.
    statement: Result<String, usize>,
    /// The statement with the second signature and the name of its key.
    second: Option<(String, String)>,
    /// The cell of the second key, where it is another one than that of the first.
    second_cell: Option<String>,
    /// What a good statement says, and its hash.
    says: Option<(Vec<String>, String)>,
}

impl Case {
    /// A line for a receiver that expects everything as in the samples, with some facts changed.
    pub fn new(
        (name, typ, expect): (&str, &str, &str),
        text: &str,
        key: &TestKey,
        changed: &[(&str, &str)],
    ) -> Self {
        let usual = [
            AUDIENCE,
            CELL,
            "live",
            expect,
            ISSUER,
            &key.alg.write(),
            CELL,
            "live",
            ISSUER,
            key.kid,
            key.kid,
            name,
            MADE,
            "first",
            "0",
            typ,
        ];
        let mut facts: BTreeMap<String, String> = FACTS
            .iter()
            .zip(usual)
            .map(|(fact, value)| ((*fact).to_owned(), value.to_owned()))
            .collect();
        for (fact, value) in changed {
            let before = facts.insert((*fact).to_owned(), (*value).to_owned());
            assert!(
                before.is_some_and(|before| before != *value),
                "{name}: {fact}"
            );
        }
        Self {
            facts,
            statement: Ok(text.to_owned()),
            second: None,
            second_cell: None,
            says: None,
        }
    }

    /// A line whose text is only long.
    pub fn filled(name: (&str, &str, &str), letters: usize) -> Self {
        Self {
            statement: Err(letters),
            ..Self::new(name, "A", &P256, &[])
        }
    }

    pub fn with_second(self, text: &str, key: &TestKey) -> Self {
        Self {
            second: Some((text.to_owned(), key.kid.to_owned())),
            ..self
        }
    }

    /// Registers the second key for another cell.
    pub fn with_second_cell(self, cell: &str) -> Self {
        Self {
            second_cell: Some(cell.to_owned()),
            ..self
        }
    }

    /// Adds what the statement says.
    pub fn saying(self, values: Vec<String>) -> Self {
        let hash = base64url(Hash::of(self.text().as_bytes()).as_bytes());
        Self {
            says: Some((values, hash)),
            ..self
        }
    }

    pub fn fact(&self, name: &str) -> &str {
        &self.facts[name]
    }

    pub fn values(&self) -> &[String] {
        self.says.as_ref().map_or(&[], |(values, _)| values)
    }

    fn text(&self) -> String {
        match &self.statement {
            Ok(text) => text.clone(),
            Err(letters) => "A".repeat(*letters),
        }
    }

    pub fn row(&self) -> Object {
        let facts: Vec<(&str, &str)> = self
            .facts
            .iter()
            .map(|(fact, value)| (fact.as_str(), value.as_str()))
            .collect();
        let mut row = row(&facts);
        let mut put = |name: &str, value| row.put(name, value).unwrap();
        match &self.statement {
            Ok(text) => put("parts", parts(text)),
            Err(letters) => put("filled", Value::Text(letters.to_string())),
        }
        if let Some((text, key)) = &self.second {
            put("second_parts", parts(text));
            put("second_public_of", Value::Text(key.clone()));
        }
        if let Some(cell) = &self.second_cell {
            put("second_key_cell", Value::Text(cell.clone()));
        }
        if let Some((values, hash)) = &self.says {
            put("values", Value::List(values.clone()));
            put("hash", Value::Text(hash.clone()));
        }
        row
    }

    pub fn from_row(mut row: Object) -> Self {
        let facts = FACTS.map(|fact| (fact.to_owned(), text(&mut row, fact)));
        let statement = joined(&mut row, "parts")
            .ok_or_else(|| text(&mut row, "filled").parse().expect("a number"));
        let second = joined(&mut row, "second_parts")
            .map(|parts| (parts, text(&mut row, "second_public_of")));
        let second_cell = optional(&mut row, "second_key_cell");
        let says = optional(&mut row, "hash").map(|hash| match row.take("values") {
            Some(Value::List(values)) => (values, hash),
            _ => panic!("a hash without values"),
        });
        row.finish().unwrap();
        Self {
            facts: facts.into(),
            statement,
            second,
            second_cell,
            says,
        }
    }

    fn keys<T: Kind>(&self) -> Keys {
        let entry = |kid: &str, alg: Algorithm, public_of: &str, cell: &str| {
            Key::new::<T>(
                w(kid),
                alg,
                w(self.fact("key_iss")),
                w(cell),
                w(self.fact("key_env")),
                &public(public_of).1,
            )
            .unwrap()
        };
        let alg = w(self.fact("key_alg"));
        let cell = self.fact("key_cell");
        let first = entry(self.fact("key_kid"), alg, self.fact("key_public_of"), cell);
        let mut keys = vec![first];
        if let Some((_, second)) = &self.second
            && second != self.fact("key_kid")
        {
            let cell = self.second_cell.as_deref().unwrap_or(cell);
            keys.push(entry(second, public(second).0, second, cell));
        }
        Keys::new(keys).unwrap()
    }

    fn check<T: Judged>(&self) {
        let name = self.fact("name");
        let (cell, tolerance) = (w(self.fact("cell")), self.fact("tolerance_ms"));
        let expected = Expected {
            issuer: self.fact("issuer"),
            audience: self.fact("audience"),
            cell: &cell,
            env: w(self.fact("env")),
            now: w(self.fact("now")),
            tolerance: Tolerance::from_millis(tolerance.parse().unwrap()).unwrap(),
        };
        let (keys, register) = (self.keys::<T>(), Register::read(self.fact("register")));
        let second = self.second.as_ref();
        let second = second.map(|(text, _)| Statement::received(text.clone()));
        let both = second.as_ref().filter(|_| needs_two::<T>());
        let received = Statement::received(self.text());
        let result = T::judge(received, both, &expected, &keys, register).and_then(|checked| {
            match second.as_ref().filter(|_| !needs_two::<T>()) {
                Some(second) => checked.also_signed(second, &keys).map(|_| ()),
                None => Ok(()),
            }?;
            Ok(checked)
        });
        assert_eq!(
            outcome(result.as_ref().err().copied()),
            self.fact("expect"),
            "{name}"
        );
        let Ok(checked) = result else {
            assert!(self.says.is_none(), "{name}");
            return;
        };
        let (values, hash) = self.says.as_ref().expect("what a good line says");
        let mut said = checked.common().meaning();
        said.extend(checked.body().meaning());
        assert_eq!(said, *values, "{name}");
        let payload = unbase64url(checked.as_str().split('.').nth(1).unwrap());
        assert_payload_says(payload.as_bytes(), values, name);
        assert_eq!(base64url(checked.hash().as_bytes()), *hash, "{name}");
        assert_eq!(
            checked.payload_hash(),
            Hash::of(payload.as_bytes()),
            "{name}"
        );
        let (kid, alg) = (w(self.fact("key_kid")), w(self.fact("key_alg")));
        let draft = Draft::new(alg, &kid, checked.common(), checked.body()).unwrap();
        let (signed, _) = checked.as_str().rsplit_once('.').unwrap();
        assert_eq!(draft.bytes(), signed.as_bytes(), "{name}");
    }

    /// Checks the statement as its receiver would, and compares everything that comes out.
    pub fn run(&self) {
        match self.fact("typ") {
            Instruction::TYP => self.check::<Instruction>(),
            Permit::TYP => self.check::<Permit>(),
            Gate::TYP => self.check::<Gate>(),
            Connector::TYP => self.check::<Connector>(),
            Cover::TYP => self.check::<Cover>(),
            Stop::TYP => self.check::<Stop>(),
            Root::TYP => self.check::<Root>(),
            Witness::TYP => self.check::<Witness>(),
            Session::TYP => self.check::<Session>(),
            StaffSession::TYP => self.check::<StaffSession>(),
            PinProof::TYP => self.check::<PinProof>(),
            UssdInput::TYP => self.check::<UssdInput>(),
            Software::TYP => self.check::<Software>(),
            StaffKeys::TYP => self.check::<StaffKeys>(),
            other => panic!("{other}"),
        }
    }
}

/// Method and bytes of a key of `keys.json`.
fn public(kid: &str) -> (Algorithm, Vec<u8>) {
    read("keys.json")
        .into_iter()
        .find_map(|mut entry| {
            let found = text(&mut entry, "kid") == kid;
            found.then(|| {
                let alg = w(&text(&mut entry, "alg"));
                (alg, unhex(&text(&mut entry, "public_hex")))
            })
        })
        .expect("a key of keys.json")
}

/// Every sample signed with Ed25519, and the first of each type with ES256 as well.
#[derive(Default)]
pub struct RightCases {
    pub cases: Vec<Case>,
    types: Vec<&'static str>,
}

impl Visitor for RightCases {
    fn visit<T: Judged>(&mut self, name: &str, jti: &str, body: T) {
        let common = common_of(jti, &body);
        let mut values = common.meaning();
        values.extend(body.meaning());
        let first = !self.types.contains(&T::TYP);
        if first {
            self.types.push(T::TYP);
        }
        for (key, other) in [(&ED25519, &P256), (&P256, &ED25519)] {
            if key.kid == P256.kid && !first {
                continue;
            }
            let name = format!("{name}, {}", key.alg.write());
            let changed = [("audience", audience_of::<T>())];
            let changed = if audience_of::<T>() == AUDIENCE {
                changed.get(1..).unwrap()
            } else {
                changed.as_slice()
            };
            let made = key.make(&common, &body);
            let mut case = Case::new((&name, T::TYP, "ok"), made.as_str(), key, changed);
            if needs_two::<T>() {
                case = case.with_second(other.make(&common, &body).as_str(), other);
            }
            self.cases.push(case.saying(values.clone()));
        }
    }
}

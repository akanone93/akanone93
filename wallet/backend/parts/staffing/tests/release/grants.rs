// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rights of staff as a cell holds them: the list of a key ceremony, two access
//! administrators, and an assignment that both have signed.

use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, Ed25519KeyPair, KeyPair as _};
use kit_testdb::TestDb;
use proofs::{
    Algorithm, CellId, Common, Date, Draft, Effect, Env, Hash, Instant, StaffContent, StaffKey,
    StaffKeys, StaffKind, Text, Word,
};

use super::wire::Signer;
use crate::{CELL, CREDENTIAL, PORTAL, RELYING, hex, url};

pub(crate) const CONSOLE: &str = "https://safety.wallet.example";
/// The member who signs in.
pub(crate) const MEMBER: &str = "00000000-0000-7000-8000-000000000011";
const ADMINISTRATORS: [&str; 2] = [
    "00000000-0000-7000-8000-0000000000a1",
    "00000000-0000-7000-8000-0000000000a2",
];
const CAUSE_ID: &str = "00000000-0000-7000-8000-0000000000ff";

fn read<W: Word>(text: &str) -> W {
    W::read(text).unwrap()
}

fn now() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    u64::try_from(now.unwrap().as_millis()).unwrap()
}

fn person(uuid: &str) -> String {
    let bytes: Vec<u8> = (0..32)
        .step_by(2)
        .map(|at| u8::from_str_radix(&uuid.replace('-', "")[at..at + 2], 16).unwrap())
        .collect();
    kit_ids::StaffId::from_bytes(bytes.try_into().unwrap())
        .unwrap()
        .to_string()
}

pub(crate) struct Administration {
    keys: [Signer; 2],
    /// The files `site`, `custodians` and `staff-keys` of every reading program.
    pub(crate) files: Vec<(&'static str, Vec<u8>)>,
}

impl Administration {
    /// Two custodians sign the list with the keys of the two administrators and of the member.
    pub(crate) fn new(member: &Signer) -> Self {
        let keys = [(); 2].map(|()| Signer::with(&ECDSA_P256_SHA256_ASN1_SIGNING));
        let days: (Date, Date) = (read("2026-01-01"), read("2030-01-01"));
        let key = |uuid: &str, credential: &[u8], public: &[u8]| {
            StaffKey::new(read(&person(uuid)), credential, public, days).unwrap()
        };
        let list = StaffKeys {
            n: 1,
            before: None,
            keys: vec![
                key(ADMINISTRATORS[0], b"admin-0", &keys[0].public()),
                key(ADMINISTRATORS[1], b"admin-1", &keys[1].public()),
                key(MEMBER, CREDENTIAL, &member.public()),
            ],
        };
        let custodians: Vec<Ed25519KeyPair> = (0..2)
            .map(|_| Ed25519KeyPair::generate().unwrap())
            .collect();
        let at = now() - 1000;
        let common = Common {
            iss: read("custodians"),
            aud: vec![read("staff")],
            cell: read::<CellId>(CELL),
            env: Env::Test,
            iat: Instant::from_millis(at).unwrap(),
            exp: Instant::from_millis(at + 3_600_000).unwrap(),
            jti: read("skl_01m8qedc00e008000000000001"),
        };
        let statements: Vec<String> = custodians
            .iter()
            .enumerate()
            .map(|(n, pair)| {
                let kid: Text = read(&format!("custodian-{n}"));
                let draft = Draft::new(Algorithm::EdDsa, &kid, &common, &list).unwrap();
                let signature = pair.sign(draft.bytes());
                draft.sign(signature.as_ref()).unwrap().as_str().to_owned()
            })
            .collect();
        let custodians: String = custodians
            .iter()
            .enumerate()
            .map(|(n, pair)| format!("custodian-{n} {}\n", hex(pair.public_key().as_ref())))
            .collect();
        let site = format!(
            "relying-party {RELYING}\nportal {PORTAL}\nconsole {CONSOLE}\nmodel model-one\n"
        );
        let files = vec![
            ("site", site.into_bytes()),
            ("custodians", custodians.into_bytes()),
            ("staff-keys", statements.join(" ").into_bytes()),
        ];
        Self { keys, files }
    }

    /// The two administrators as persons of the module, and in the own table of each reading
    /// program as access administrators. How the first ones of a cell come to be is not decided
    /// by any document and waits for the maintainer: here their assignment is test data.
    pub(crate) fn first_administrators(&self, db: &TestDb, schemas: &[&str]) {
        for (n, (uuid, key)) in ADMINISTRATORS.iter().zip(&self.keys).enumerate() {
            let public = hex(&key.public());
            write(
                db,
                &format!(
                    "INSERT INTO staff.person (cause_id, id, name_sealed, work_email_sealed, \
                     work_phone_sealed, unit, place, person_group, state, invited_by, \
                     invited_with) VALUES ('{CAUSE_ID}', '{uuid}', '\\x01', '\\x01', '\\x01', \
                     'finance', 'office', 'cell', 'active', '{CAUSE_ID}', '{MEMBER}'); \
                     INSERT INTO staff.credential (cause_id, id, person_id, credential_id, \
                     public_key, thumbprint, model, kind, state, approved_by) VALUES \
                     ('{CAUSE_ID}', '{uuid}', '{uuid}', '\\x{}', '\\x{public}', \
                     sha256('\\x{public}'), 'model-one', 'security_key', 'active', '{MEMBER}')",
                    hex(format!("admin-{n}").as_bytes())
                ),
            );
            for schema in schemas {
                write(
                    db,
                    &format!(
                        "INSERT INTO {schema}.kit_staff_right (cause_id, assignment, person, \
                         rights, from_day, until_day, scoped) VALUES ('{CAUSE_ID}', '{uuid}', \
                         '{uuid}', '{{wallet.staff.rights}}', current_date - 1, \
                         current_date + 30, false)"
                    ),
                );
            }
        }
    }

    /// An assignment of a role with these rights to the member, as the module keeps it after
    /// both administrators have signed, one of them at the safety console.
    pub(crate) fn assign(&self, db: &TestDb, right: &str) {
        let id = "00000000-0000-7000-8000-0000000000b1";
        write(
            db,
            &format!(
                "INSERT INTO staff.role (cause_id, code, rights, change_id) \
                 VALUES ('{CAUSE_ID}', 'config_viewer', '{{{right}}}', '{id}')"
            ),
        );
        let days = "to_char(current_date - 1, 'YYYY-MM-DD') || ' ' || \
                    to_char(current_date + 30, 'YYYY-MM-DD')";
        let days = db.ask(&format!("SELECT {days}"));
        let (from, until) = days.split_once(' ').unwrap();
        let text = db.ask(&format!(
            "SELECT staff.assignment_text('{MEMBER}', 'config_viewer', '{{}}', '{{}}', NULL, \
             NULL, '{from}', '{until}')"
        ));
        let begun = now() - 25 * 3_600_000;
        let digest = Hash::of(text.as_bytes());
        let reference = hex(&digest.as_bytes()[..16]);
        let content = StaffContent {
            kind: read::<StaffKind>("access"),
            op: read("staff.AssignRole"),
            reference: read(&reference_of(&reference)),
            digest,
            effect: read::<Effect>("loosens"),
            amount: None,
            currency: None,
            to: None,
            not_before: Instant::from_millis(begun).unwrap(),
            expires: Instant::from_millis(begun + 24 * 3_600_000).unwrap(),
        };
        let signed = content.write().unwrap();
        write(
            db,
            &format!(
                "INSERT INTO staff.change (cause_id, id, module, kind, op, ref, digest, content, \
                 signed_content, effect, class, prepared_by, prepared_at, reason_sealed, \
                 subject_id, party_ids, expires_at, approved_at, acts_at, state) VALUES \
                 ('{CAUSE_ID}', '{id}', 'staff', 'access', 'staff.AssignRole', '{reference}', \
                 '\\x{}', '\\x01', '\\x{}', 'loosens', 4, '{}', now() - interval '25 hours', \
                 '\\x01', '{MEMBER}', '{{}}', now() + interval '1 hour', now(), now(), \
                 'applied'); \
                 INSERT INTO staff.assignment (cause_id, id, person_id, role_code, rights, \
                 units, places, from_date, until_date, change_id) VALUES ('{CAUSE_ID}', '{id}', \
                 '{MEMBER}', 'config_viewer', '{{{right}}}', '{{}}', '{{}}', '{from}', \
                 '{until}', '{id}'); \
                 INSERT INTO staff.assignment_right (cause_id, assignment_id, person_id, \
                 right_name) VALUES ('{CAUSE_ID}', '{id}', '{MEMBER}', '{right}')",
                hex(digest.as_bytes()),
                hex(signed.as_bytes()),
                ADMINISTRATORS[0],
            ),
        );
        for (n, origin, word) in [(0, PORTAL, "portal"), (1, CONSOLE, "console")] {
            self.sign(db, id, &content, (n, origin, word));
        }
        write(
            db,
            &format!(
                "INSERT INTO staff.list_version (cause_id, number, assignment_id) \
                 VALUES ('{CAUSE_ID}', 1, '{id}')"
            ),
        );
    }

    fn sign(
        &self,
        db: &TestDb,
        change: &str,
        content: &StaffContent,
        (n, origin, word): (usize, &str, &str),
    ) {
        let nonce = [u8::try_from(n + 1).unwrap(); 32];
        let challenge = content.challenge(&nonce).unwrap();
        let client = format!(
            r#"{{"type":"webauthn.get","challenge":"{}","origin":"{origin}","crossOrigin":false}}"#,
            url(challenge.as_bytes())
        );
        let data = [
            Hash::of(RELYING.as_bytes()).as_bytes().as_slice(),
            &[0x05, 0, 0, 0, 1],
        ]
        .concat();
        let bytes = [data.as_slice(), Hash::of(client.as_bytes()).as_bytes()].concat();
        let signature = self.keys[n].sign(&bytes);
        let person = ADMINISTRATORS[n];
        write(
            db,
            &format!(
                "INSERT INTO staff.signature (cause_id, change_id, person_id, content_hash, \
                 credential_id, origin, nonce, authenticator_data, client_data, signature) \
                 VALUES ('{CAUSE_ID}', '{change}', '{person}', '\\x01', '{person}', '{word}', \
                 '\\x{}', '\\x{}', '\\x{}', '\\x{}')",
                hex(&nonce),
                hex(&data),
                hex(client.as_bytes()),
                hex(&signature)
            ),
        );
    }

    /// Ends the assignment, as `staff.EndAssignment` does.
    pub(crate) fn take_away(db: &TestDb) {
        let id = "00000000-0000-7000-8000-0000000000b1";
        write(
            db,
            &format!(
                "UPDATE staff.assignment SET ended_at = now(), ended_by = '{}' WHERE id = '{id}'; \
                 UPDATE staff.assignment_right SET ended_at = now() WHERE assignment_id = '{id}'; \
                 INSERT INTO staff.list_version (cause_id, number, assignment_id) \
                 VALUES ('{CAUSE_ID}', 2, '{id}')",
                ADMINISTRATORS[0]
            ),
        );
    }
}

fn reference_of(hex: &str) -> String {
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// Writes past the triggers of the tables, as test data.
fn write(db: &TestDb, statements: &str) {
    let tables = [
        "staff.person",
        "staff.credential",
        "staff.role",
        "staff.change",
        "staff.signature",
        "staff.assignment",
        "staff.assignment_right",
        "staff.list_version",
        "staff.kit_staff_right",
        "config.kit_staff_right",
    ];
    let all = |word: &str| {
        let lines = tables.map(|table| format!("ALTER TABLE {table} {word} TRIGGER USER;"));
        lines.join(" ")
    };
    db.psql(
        "postgres",
        &[&format!(
            "BEGIN; {} {statements}; {} COMMIT",
            all("DISABLE"),
            all("ENABLE ALWAYS").replace("ENABLE ALWAYS", "ENABLE")
        )],
    )
    .unwrap();
}

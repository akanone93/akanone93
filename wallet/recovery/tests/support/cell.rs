// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! An old cell as the archive has it: rows written in the form of the tap, roots signed by the
//! watch and the second place, phones that confirm, and a new cell in memory.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use proofs::{
    Amount, Binding, Channel, Connector, Hash, InboundSeen, Instant, Keys, Money, Object, Payee,
    PayeeName, Payment, PhoneSignature, Reference, Release, Releases, Root, RowKey, Seen,
    SignedBytes, Step, Value, Witness, Word as _, content,
};
use wallet_recovery::Fault;
use wallet_recovery::books::Account;
use wallet_recovery::changes::Profile;
use wallet_recovery::ports::{Departure, Engine, Keyring, Outside, Received, Restored, Trust};
use wallet_tap::pgoutput::{Change, Kind};
use wallet_verify::roots::{Heads, Public, Stamp, seal};
use wallet_verify::{Archive, Entry, Fault as Unfit, start};

use crate::support::{CELL, TestKey, uuid, w};

pub(crate) use proofs::MovementType;

pub(crate) const DATABASE: &str = "ledger";
pub(crate) const PAYER: &str = "pty_01jv0000000000000000000001";
pub(crate) const PAYEE: &str = "pty_01jv0000000000000000000002";
pub(crate) const PHONE: &str = "phone:+251911223344";

/// The accounts: 1 the payer, 2 the payee, 3 settlement and clearing, 4 the payee's second.
pub(crate) const A: u32 = 1;
pub(crate) const B: u32 = 2;
pub(crate) const HOUSE: u32 = 3;

pub(crate) fn movement_id(n: u32) -> String {
    uuid(100_000 + n)
}

pub(crate) fn stamp(cell: &str, part: &str) -> Stamp {
    Stamp {
        issuer: w(&format!("spiffe://{cell}.live/{part}")),
        audience: w(&format!("spiffe://{cell}.live/recovery")),
        cell: w(cell),
        env: w("live"),
    }
}

pub(crate) fn public(cell: &str) -> Public {
    let of = |part: &str, seed| {
        let stamp = stamp(cell, part);
        let key = TestKey::new(part, seed);
        let keys = proofs::Key::new::<Root>(
            w(part),
            proofs::Algorithm::EdDsa,
            stamp.issuer.clone(),
            stamp.cell.clone(),
            stamp.env,
            key.public(),
        );
        let witness = proofs::Key::new::<Witness>(
            w(part),
            proofs::Algorithm::EdDsa,
            stamp.issuer.clone(),
            stamp.cell.clone(),
            stamp.env,
            key.public(),
        );
        let key = if part == "watch" { keys } else { witness };
        (stamp, Keys::new(vec![key.unwrap()]).unwrap())
    };
    Public {
        watch: of("watch", 1),
        second: of("second", 2),
    }
}

/// An archive in memory.
#[derive(Default)]
pub(crate) struct Memory(pub(crate) Mutex<BTreeMap<(String, u64), Vec<u8>>>);

impl Archive for Memory {
    fn put(&self, stream: &str, n: u64, bytes: &[u8]) -> Result<(), Unfit> {
        let mut all = self.0.lock().unwrap();
        all.insert((stream.to_owned(), n), bytes.to_vec());
        Ok(())
    }
    fn keeps_ms(&self) -> Result<u64, Unfit> {
        Ok(u64::MAX)
    }
    fn get(&self, stream: &str, n: u64) -> Result<Option<Vec<u8>>, Unfit> {
        Ok(self.0.lock().unwrap().get(&(stream.to_owned(), n)).cloned())
    }
}

/// The writer of the old cell's archive.
pub(crate) struct Old<S> {
    pub(crate) archive: S,
    head: (u64, Hash),
    root: (u64, Hash),
    end: u64,
}

impl<S: Archive> Old<S> {
    pub(crate) fn new(archive: S) -> Self {
        Self {
            archive,
            head: (0, start()),
            root: (0, start()),
            end: 0,
        }
    }

    /// One transaction: `(table, "insert" or "update", columns)` for each row.
    pub(crate) fn tx(&mut self, rows: &[Row]) {
        self.end += 1;
        for (ord, (table, kind, columns)) in (1..).zip(rows) {
            let change = Change {
                table: (*table).into(),
                kind: match *kind {
                    "insert" => Kind::Insert,
                    "update" => Kind::Update,
                    _ => Kind::Delete,
                },
                new: columns
                    .iter()
                    .map(|(n, v)| ((*n).to_owned(), v.clone()))
                    .collect(),
                old: Vec::new(),
            };
            let body = wallet_tap::body(
                DATABASE,
                self.end,
                u64::try_from(rows.len()).unwrap(),
                ord,
                &change,
            );
            let entry = Entry::after(self.head, body.unwrap()).unwrap();
            let bytes = entry.write().unwrap();
            self.archive
                .put(DATABASE, entry.seq, bytes.as_bytes())
                .unwrap();
            self.head = (entry.seq, entry.hash().unwrap());
        }
    }

    /// Signs and stores the next root; returns its number.
    pub(crate) fn seal(&mut self, cell: &str) -> u64 {
        let n = self.root.0 + 1;
        let heads = Heads::from([(DATABASE.to_owned(), self.head)]);
        let hash = seal(
            &self.archive,
            (&stamp(cell, "watch"), &TestKey::new("watch", 1)),
            (&stamp(cell, "second"), &TestKey::new("second", 2)),
            (n, self.root.1),
            &heads,
            Instant::from_millis(10_000 + n).unwrap(),
        )
        .unwrap();
        self.root = (n, hash);
        n
    }
}

pub(crate) type Row = (&'static str, &'static str, Vec<(&'static str, String)>);

pub(crate) fn account(n: u32, owner: &str) -> Row {
    let mut columns = vec![("id", uuid(n)), ("currency", "ETB".into())];
    if !owner.is_empty() {
        columns.push(("owner_ref", owner.into()));
    }
    ("ledger.account", "insert", columns)
}

pub(crate) fn wallet(account: u32, number: &str) -> Row {
    let columns = vec![("number", number.into()), ("account_id", uuid(account))];
    ("wallet.wallet", "insert", columns)
}

/// The accounts and the number by which the payee is known.
pub(crate) fn opening() -> Vec<Row> {
    vec![
        account(A, PAYER),
        account(B, PAYEE),
        account(HOUSE, ""),
        account(4, PAYEE),
        wallet(B, &confirmation(1, 1).1),
    ]
}

pub(crate) struct Moved {
    pub(crate) n: u32,
    pub(crate) kind: &'static str,
    pub(crate) from: u32,
    pub(crate) to: u32,
    pub(crate) amount: u64,
}

impl Moved {
    pub(crate) fn p2p(n: u32, amount: u64) -> Self {
        Self {
            n,
            kind: "p2p_transfer",
            from: A,
            to: B,
            amount,
        }
    }

    pub(crate) fn created_ms(&self) -> u64 {
        1_000 + u64::from(self.n)
    }

    /// The movement's row, its journal and its two lines.
    pub(crate) fn rows(&self) -> Vec<Row> {
        let outside = self.kind != "p2p_transfer" && self.kind != "own_transfer";
        let inbound = self.kind == "bank_transfer_in";
        let party = if inbound { PAYEE } else { PAYER };
        let to_party = if outside && !inbound { "" } else { PAYEE };
        let movement = vec![
            ("id", movement_id(self.n)),
            ("reference", format!("REF{}", self.n)),
            ("movement_type", self.kind.into()),
            ("state", "pending".into()),
            ("party", party.into()),
            ("source", uuid(self.from)),
            ("destination", uuid(self.to)),
            ("destination_party", to_party.into()),
            ("currency", "ETB".into()),
            ("amount", self.amount.to_string()),
            ("total", self.amount.to_string()),
            ("created_ms", self.created_ms().to_string()),
        ];
        let mut rows = vec![("movement.movement", "insert", movement)];
        rows.extend(journal(
            200_000 + self.n,
            self.n,
            self.from,
            self.to,
            self.amount,
        ));
        rows
    }
}

pub(crate) fn journal(j: u32, movement: u32, from: u32, to: u32, amount: u64) -> Vec<Row> {
    let line = |no: u32, account: u32, side: &str| {
        let columns = vec![
            ("journal_id", uuid(j)),
            ("line_no", no.to_string()),
            ("account_id", uuid(account)),
            ("side", side.into()),
            ("amount", amount.to_string()),
            ("currency", "ETB".into()),
        ];
        ("ledger.line", "insert", columns)
    };
    let journal = vec![("id", uuid(j)), ("movement_id", movement_id(movement))];
    vec![
        ("ledger.journal", "insert", journal),
        line(1, from, "debit"),
        line(2, to, "credit"),
    ]
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn veil(plain: &[u8]) -> Vec<u8> {
    plain.iter().map(|b| b ^ 0x5a).collect()
}

pub(crate) fn proof(movement: u32, sealed: &str) -> Row {
    let columns = vec![
        ("movement_id", movement_id(movement)),
        ("sealed", format!("\\x{sealed}")),
    ];
    ("kit.sealed_proofs", "insert", columns)
}

/// The confirmed content of a payment of `minor` to the payee, and the number in it.
pub(crate) fn confirmation(minor: u64, quote: u32) -> (String, String) {
    confirmation_of(minor, quote, MovementType::P2pTransfer)
}

pub(crate) fn confirmation_of(minor: u64, quote: u32, kind: MovementType) -> (String, String) {
    let payment = Payment {
        movement: kind,
        step: Step::Order,
        amount: Money::new(minor, w("ETB")).unwrap(),
        payee: Payee::new(w(PHONE), None).unwrap(),
        name: PayeeName::Confirmed(w("Abebe Bikila")),
        charges: Money::new(0, w("ETB")).unwrap(),
        exchange: None,
        date: None,
        from: None,
    };
    let binding = Binding {
        reference: Reference::Quote(w(&format!("qte_01jv000000000000000{quote:07}"))),
        until: Instant::from_millis(4_000_000_000_000).unwrap(),
    };
    let content = content(&payment, &binding, Channel::App).unwrap();
    let to = content.row(RowKey::ToAccount).unwrap().write();
    (content.write().unwrap(), to)
}

pub(crate) struct Phone(EcdsaKeyPair);

impl Phone {
    pub(crate) fn new() -> Self {
        Self(EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap())
    }

    /// The sealed evidence, signed with the approval key, without a PIN.
    pub(crate) fn sealed(&self, content: &str) -> String {
        let shown = proofs::Shown {
            release: w("rel-1"),
            language: w("en"),
            lines: Hash::of(b"lines"),
        }
        .write()
        .unwrap();
        let signed = SignedBytes::new(&w(CELL), content.as_bytes(), shown.as_bytes());
        let signature = self.0.sign(&SystemRandom::new(), signed.as_bytes());
        let signature: [u8; 64] = signature.unwrap().as_ref().try_into().unwrap();
        let thumbprint = proofs::PersonKey::new(self.0.public_key().as_ref())
            .unwrap()
            .thumbprint();
        let members = [
            ("content", content.to_owned()),
            ("shown", shown),
            ("challenge", signed.challenge().write()),
            ("device", "device-1".to_owned()),
            ("method", "signature".to_owned()),
            ("key", thumbprint.write()),
            ("signature", PhoneSignature::from(signature).write()),
        ];
        let mut object = Object::new();
        for (name, value) in members {
            object.put(name, Value::Text(value)).unwrap();
        }
        hex(&veil(object.write().as_bytes()))
    }

    /// A genuine payment of `minor`: its rows and its proof.
    pub(crate) fn pays(&self, n: u32, minor: u64) -> Vec<Row> {
        let mut rows = Moved::p2p(n, minor).rows();
        rows.push(proof(n, &self.sealed(&confirmation(minor, n).0)));
        rows
    }
}

impl Phone {
    /// A genuine payment of `minor` to an account at a bank.
    pub(crate) fn sends_out(&self, n: u32, minor: u64) -> Vec<Row> {
        let mut out = Moved::p2p(n, minor);
        (out.kind, out.to) = ("bank_transfer_out", HOUSE);
        let mut rows = out.rows();
        let content = confirmation_of(minor, n, MovementType::BankTransferOut).0;
        rows.push(proof(n, &self.sealed(&content)));
        rows
    }
}

pub(crate) struct Persons(pub(crate) Vec<u8>);

impl Trust for Persons {
    fn unseal(&self, sealed: &[u8]) -> Result<Vec<u8>, Fault> {
        Ok(veil(sealed))
    }
    fn person_keys(&self, party: &str) -> Result<Vec<(String, Vec<u8>)>, Fault> {
        let key = (party == PAYER).then(|| ("approval".to_owned(), self.0.clone()));
        Ok(key.into_iter().collect())
    }
}

pub(crate) fn keyring(phone: &Phone) -> Keyring<Persons> {
    let pins = stamp(CELL, "pin");
    let connectors = stamp(CELL, "connector");
    let pin = TestKey::new("pin", 4);
    let connector = TestKey::new("connector", 3);
    let key = |stamp: &Stamp, kid: &str, public: &[u8], connectors: bool| {
        let (algorithm, issuer) = (proofs::Algorithm::EdDsa, stamp.issuer.clone());
        let (cell, env) = (stamp.cell.clone(), stamp.env);
        let key = if connectors {
            proofs::Key::new::<proofs::Connector>(w(kid), algorithm, issuer, cell, env, public)
        } else {
            proofs::Key::new::<proofs::PinProof>(w(kid), algorithm, issuer, cell, env, public)
        };
        Keys::new(vec![key.unwrap()]).unwrap()
    };
    Keyring {
        cell: w(CELL),
        pins: (pins.clone(), key(&pins, "pin", pin.public(), false)),
        connectors: (
            connectors.clone(),
            key(&connectors, "connector", connector.public(), true),
        ),
        releases: Releases::new(vec![Release {
            digest: w("rel-1"),
            languages: vec![w("en")],
        }])
        .unwrap(),
        trust: Persons(phone.0.public_key().as_ref().to_vec()),
    }
}

/// Gates and statements.
#[derive(Default)]
pub(crate) struct World {
    pub(crate) left: Mutex<BTreeMap<String, Vec<Departure>>>,
    pub(crate) originals: Mutex<BTreeMap<String, String>>,
    pub(crate) statements: Mutex<BTreeMap<(String, String), Received>>,
}

impl Outside for World {
    async fn departures(&self, exit: &str) -> Result<Vec<Departure>, Fault> {
        let left = self.left.lock().unwrap();
        Ok(left.get(exit).cloned().unwrap_or_default())
    }
    async fn original(&self, movement: &str) -> Result<Option<String>, Fault> {
        Ok(self.originals.lock().unwrap().get(movement).cloned())
    }
    async fn received(&self, connector: &str, reference: &str) -> Result<Option<Received>, Fault> {
        let key = (connector.to_owned(), reference.to_owned());
        Ok(self.statements.lock().unwrap().get(&key).cloned())
    }
}

/// The engine of a new cell in memory. Wallets cannot go below zero. It can be told to stop at
/// a call, before or after it has done the work.
#[derive(Default)]
pub(crate) struct Cell {
    pub(crate) values: Mutex<Vec<Profile>>,
    pub(crate) accounts: Mutex<BTreeMap<String, Account>>,
    pub(crate) held: Mutex<BTreeMap<String, Restored>>,
    calls: AtomicU32,
    pub(crate) stop_at: AtomicU32,
}

impl Cell {
    fn call(&self) -> Result<bool, Fault> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        let stop = self.stop_at.load(Ordering::SeqCst);
        // Odd numbers stop before the work, even ones after it.
        if stop == call * 2 - 1 {
            return Err(Fault::Port);
        }
        Ok(stop == call * 2)
    }

    fn balance(&self, held: &BTreeMap<String, Restored>, account: &str) -> i64 {
        held.values()
            .flat_map(|m| &m.lines)
            .filter(|l| l.account == account)
            .map(|l| {
                let amount = i64::try_from(l.amount).unwrap();
                if l.debit { -amount } else { amount }
            })
            .sum()
    }

    pub(crate) fn money(&self, account: u32) -> i64 {
        self.balance(&self.held.lock().unwrap(), &uuid(account))
    }
}

impl Engine for Cell {
    async fn restore(&self, values: &[Profile]) -> Result<(), Fault> {
        let after = self.call()?;
        values.clone_into(&mut self.values.lock().unwrap());
        if after { Err(Fault::Port) } else { Ok(()) }
    }

    async fn open(&self, accounts: &[Account]) -> Result<(), Fault> {
        let after = self.call()?;
        let mut all = self.accounts.lock().unwrap();
        for account in accounts {
            all.entry(account.id.clone())
                .or_insert_with(|| account.clone());
        }
        if after { Err(Fault::Port) } else { Ok(()) }
    }

    async fn apply(&self, batch: &[Restored]) -> Result<Vec<bool>, Fault> {
        tokio::task::yield_now().await;
        let after = self.call()?;
        let accounts = self.accounts.lock().unwrap();
        let mut held = self.held.lock().unwrap();
        let mut done = Vec::new();
        for movement in batch {
            if let Some(there) = held.get(&movement.key) {
                if there != movement {
                    return Err(Fault::Differs);
                }
                done.push(true);
                continue;
            }
            let short = movement.lines.iter().any(|line| {
                let owned = accounts.get(&line.account).unwrap().owner.is_some();
                let amount = i64::try_from(line.amount).unwrap();
                line.debit && owned && self.balance(&held, &line.account) < amount
            });
            if !short {
                held.insert(movement.key.clone(), movement.clone());
            }
            done.push(!short);
        }
        if after { Err(Fault::Port) } else { Ok(done) }
    }

    async fn held(&self) -> Result<Vec<String>, Fault> {
        Ok(self.held.lock().unwrap().keys().cloned().collect())
    }

    async fn balances(&self) -> Result<Vec<Account>, Fault> {
        let held = self.held.lock().unwrap();
        let accounts = self.accounts.lock().unwrap();
        Ok(accounts
            .values()
            .map(|a| Account {
                balance: self.balance(&held, &a.id),
                ..a.clone()
            })
            .collect())
    }
}

/// The payer's wallet gets money from the institution's side before the history begins.
pub(crate) fn salary(old: &mut Old<impl Archive>, world: &World) {
    let moved = Moved {
        n: 1,
        kind: "bank_transfer_in",
        from: HOUSE,
        to: A,
        amount: 100_000,
    };
    let mut rows = opening();
    let number = "phone:+251900000001";
    rows.push(wallet(A, number));
    let mut movement = moved.rows();
    for (name, value) in &mut movement[0].2 {
        if *name == "destination_party" || *name == "party" {
            *value = PAYER.into();
        }
    }
    rows.extend(movement);
    old.tx(&rows);
    let body = Connector {
        connector: w("bank-one"),
        external_ref: w("salary"),
        raw_hash: Hash::of(b"raw"),
        seen: Seen::Inbound(InboundSeen {
            amount: Amount::new(100_000).unwrap(),
            currency: w("ETB"),
            to: w(number),
            from_hash: Hash::of(b"from"),
            network_time: Instant::from_millis(1000).unwrap(),
        }),
    };
    let at = |ms| Instant::from_millis(ms).unwrap();
    let statement = stamp(CELL, "connector")
        .sign(
            &TestKey::new("connector", 3),
            "salary",
            (at(1000), at(60_000)),
            &body,
        )
        .unwrap();
    world
        .originals
        .lock()
        .unwrap()
        .insert(movement_id(1), statement);
    let received = Received {
        amount: 100_000,
        currency: "ETB".into(),
        to: number.into(),
    };
    let key = ("bank-one".to_owned(), "salary".to_owned());
    world.statements.lock().unwrap().insert(key, received);
}

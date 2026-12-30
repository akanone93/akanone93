// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The engine as the program composes it, over the parts of this installation.

use crate::money::money;
use crate::world::{CELL, INSTITUTION, World, part};
use configuration::pack::Pack;
use configuration::sign::Cell;
use configuration::{Reader, WatchSnapshotsResponse};
use engine_part::{
    Compiler, Core, Current, Follower, NoGuard, NoPin, Outside, People, Risk, Seal, compose, trust,
};
use kit_contract::{Module, Wire};
use kit_db::{Database, DbError, Tx, Work};
use kit_ids::{BusinessZone, CellId, Clock, ClosingTime, SystemClock, SystemRandom};
use kit_program::ask::Asking;
use kit_program::tls::FolderSource;
use movement::{Ends, EndsPage, Engine, NoAnswer};
use std::sync::Arc;

/// Nothing has ended; `identity` is not in this test.
struct NothingEnded;

impl Ends for NothingEnded {
    fn since<'a>(&'a self, _: Option<&'a str>) -> Work<'a, EndsPage, NoAnswer> {
        Box::pin(async {
            Ok(EndsPage {
                ended: Vec::new(),
                position: "0".to_owned(),
                more: false,
            })
        })
    }
}

/// No wallet of this test is under a legal stop.
pub(crate) struct NoStops;

impl wallets::Stops for NoStops {
    fn holds<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: &'t wallets::About,
    ) -> Work<'t, Option<bool>, DbError> {
        Box::pin(async { Ok(Some(false)) })
    }
}

pub(crate) async fn engine(world: &World) -> (Database, Engine, ledger::Ledger) {
    let folder = &world.folder;
    let read = |name: &str| std::fs::read(folder.join(name)).unwrap();
    let pack = Pack::load(&read("pack.json"), Some(&read("base.json"))).unwrap();
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let cell = CellId::parse(CELL).unwrap();
    let of_cell = Cell {
        id: cell,
        institution: INSTITUTION.to_owned(),
        environment: "test".to_owned(),
    };
    let compiler = Compiler {
        pack: pack.clone(),
        clock: clock.clone(),
        currency: money(0).currency(),
    };
    let reader = Arc::new(Reader::empty(
        pack.clone(),
        Arc::new(compiler),
        clock.clone(),
        Arc::new(trust(&folder.join("keys"), of_cell).unwrap()),
    ));
    let own = part(Module::Movement);
    let source = Arc::new(FolderSource::new(world.certificates(own)));
    let home = crate::world::home(own);
    let follower = Follower::new(home, source.clone(), world.config_at).unwrap();
    // A snapshot with one changed limit under the old signatures is not taken.
    let mut wire = follower.ask(&reader).await.unwrap().write();
    let snapshots = wire["snapshots"].as_array_mut().unwrap();
    for snapshot in snapshots {
        for document in snapshot["documents"].as_array_mut().unwrap() {
            if document["kind"] == "fees" {
                let text = r#"{"code":"std","version":1,"effectiveFrom":"2026-01-01T00:00:00.000Z","rules":[]}"#;
                document["content"] = base64(text).into();
            }
        }
    }
    let answer = WatchSnapshotsResponse::accept(wire).unwrap();
    assert!(reader.follow(&answer).is_err());
    assert!(!reader.ready());
    while !reader.ready() {
        follower.follow(&reader).await;
    }
    let people = Asking::new(
        Module::Movement,
        home,
        source.clone(),
        Arc::new(SystemClock),
    )
    .reaching(Module::Parties, world.people_at, "wallet.v1.PartyService");
    let asking = Asking::new(Module::Movement, home, source, Arc::new(SystemClock)).reaching(
        Module::Risk,
        world.risk_at,
        "wallet.v1.RiskService",
    );
    let database = world.db.open("engine", kit_testdb::LIMITS);
    let core = Core {
        cell,
        country: pricing_limits::Code::parse(&pack.country).unwrap(),
        currency: money(0).currency(),
        zone: BusinessZone::parse("America/La_Paz").unwrap(),
        closing: ClosingTime::parse("00:00").unwrap(),
    };
    let outside = Outside {
        configuration: Arc::new(Current(reader)),
        screening: Arc::new(Risk(Some(asking))),
        people: Arc::new(People::new(Some(people), clock.clone())),
        ends: Arc::new(NothingEnded),
        pins: Arc::new(NoPin),
        guard: Arc::new(NoGuard),
        stops: Arc::new(NoStops),
        chain_key: Arc::new(Seal::read(&folder.join("keys/chain")).unwrap()),
    };
    let random = Arc::new(SystemRandom);
    let (engine, ledger) = compose(core, database.clone(), clock, random, outside);
    (database, engine, ledger)
}

fn base64(text: &str) -> String {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in text.as_bytes().chunks(3) {
        let mut bytes = [0_u8; 3];
        bytes[..chunk.len()].copy_from_slice(chunk);
        let all = u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]);
        for at in 0..4 {
            let sign = SIGNS[((all >> (18 - 6 * at)) & 63) as usize];
            out.push(if at <= chunk.len() { sign as char } else { '=' });
        }
    }
    out
}

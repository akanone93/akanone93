// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `movement` lists no subscriber for its events yet, so the test world carries them from its
//! outbox to `transfers`, here only.

use kit_events::{Definer, Envelope, Sender};

use crate::stage::Stage;

impl Stage {
    /// Hands every event of `movement` to `transfers`; one that was taken counts once.
    pub(crate) async fn carry(&self) {
        let rows = self.world.db.ask(
            "SELECT kind, subject::text, sequence, data FROM movement.kit_outbox \
             ORDER BY at, subject, sequence",
        );
        let definers = [Definer {
            module: "movement",
            schema: "movement",
        }];
        let cell = self.world.cell;
        let sender = Sender::new(cell, &definers);
        for (place, row) in rows.lines().enumerate() {
            let mut fields = row.splitn(4, '|');
            let [kind, subject, sequence, data] = std::array::from_fn(|_| fields.next().unwrap());
            let text = format!(
                r#"{{"specversion":"1.0","id":"evt_01jv000000e00800000000{place:04}",
                "type":"{kind}","source":"{cell}/movement","subject":"{subject}",
                "time":"2026-03-10T09:00:00.000Z","sequence":"{sequence}",
                "cause":"cau_01jv000000e00800000000000a",
                "traceparent":"00-0123456789abcdef0123456789abcdef-0123456789abcdef-01",
                "data":{data}}}"#
            );
            let news = sender.accept(Envelope::read(text.as_bytes()).unwrap());
            let mut ctx = self.own.context("transfers", "stf_1");
            let taken = self.module.movement_news(&mut ctx, &news.unwrap()).await;
            assert!(taken.is_ok(), "{kind} was not taken");
        }
    }
}

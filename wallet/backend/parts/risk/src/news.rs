// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events of other modules on their way to `risk` (`risk.md` §19).

use std::sync::Arc;

use kit_db::{Cause, Context, DbError};
use kit_events::News;
use kit_program::news::{Inbox, Taking};
use risk::{Incoming, RiskModule};

/// Hands each event to the module, once.
pub(crate) struct ToRisk(pub(crate) Arc<RiskModule>);

/// The event was not taken over; it comes again.
struct NotTaken;

impl From<DbError> for NotTaken {
    fn from(_: DbError) -> Self {
        Self
    }
}

impl Inbox for ToRisk {
    fn take<'a>(&'a self, ctx: &'a mut Context, news: &'a News) -> Taking<'a> {
        Box::pin(async move {
            let cause = Cause::job("risk.TakeEvent");
            let taken = kit_events::receive(ctx, risk::Storage, news, cause, |tx| {
                let envelope = news.envelope().clone();
                Box::pin(async move {
                    let id = envelope.id().to_string();
                    let kind = envelope.kind();
                    let event = Incoming {
                        kind: kind.rsplit_once('.').map_or(kind, |(name, _)| name),
                        id: &id,
                        at: envelope.time(),
                        data: envelope.data(),
                    };
                    let done = self.0.take_event(tx, event).await;
                    done.map_err(|_| NotTaken)
                })
            });
            taken.await.is_ok()
        })
    }
}

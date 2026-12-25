// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The notices that wait for the confirmation of a partner (`MKT-036`, `MKT-044`).

use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::PartnerId;

use crate::queries::{CloseNotice, WaitingNotices};
use crate::{Fault, MarketModule, Notice};

impl MarketModule {
    /// Sends the waiting notices, at most 100 in one run, and says how many were confirmed.
    /// One that stays unconfirmed for `market.noticeRetry` is given up.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn send_notices(&self, ctx: &mut Context) -> Result<usize, Fault> {
        let retry = i64::from(self.settings.notice_retry_seconds);
        let waiting = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<WaitingNotices>((retry, 100)).await }))
            .await?;
        let mut confirmed = 0_usize;
        for (partner, kind, subject, word, old) in waiting {
            let id = PartnerId::parse(&partner).map_err(|_| Fault::Damaged("partner"))?;
            let notice = Notice {
                kind,
                subject,
                word,
            };
            self.boundaries.step_boundary(Boundary::new(
                "market.sendNotices",
                "send",
                Moment::BeforeSending,
            ));
            let answered = self.outside.notify(id, &notice).await;
            let state = match answered {
                Ok(true) => "confirmed",
                _ if old => "given_up",
                _ => continue,
            };
            self.boundaries.step_boundary(Boundary::new(
                "market.sendNotices",
                "close",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::job("market.sendNotices"), |tx| {
                let (partner, notice) = (&partner, &notice);
                Box::pin(async move {
                    let n = notice;
                    let values = (&**partner, &*n.kind, &*n.subject, &*n.word, state);
                    tx.run::<CloseNotice>(values).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
            confirmed = confirmed.saturating_add(usize::from(state == "confirmed"));
        }
        Ok(confirmed)
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The work of the part `worker`: errands to other modules, notices to online shops, what is over,
//! and what has no news yet. Each run takes a page; whatever fails comes again later.

use kit_db::{At, Context};
use kit_flow::Round;
use kit_ids::Instant;
use serde_json::{Value, json};

use crate::core::{Work, number, parse, read_id, text};
use crate::fault::{DAMAGED, Fault};
use crate::ports::{Answer, Errand, Notice, Unanswered};
use crate::queries::{Due, Selling};
use crate::{MerchantModule, Outside};

/// Rows of one run of each kind.
const PAGE: i32 = 100;
/// Before that, the news itself is expected.
const PATIENCE: core::time::Duration = core::time::Duration::from_secs(60);

fn errand(due: &Value) -> Result<Errand, Fault> {
    let what = due.get("what").ok_or(DAMAGED)?;
    let own = |name: &str| text(what, name).map(str::to_owned);
    let maybe = |name: &str| what.get(name).and_then(Value::as_str).map(str::to_owned);
    Ok(match text(due, "task")? {
        "risk_case" => Errand::RiskCase {
            merchant: own("merchantId")?,
            reason: own("reason")?,
        },
        "review" => Errand::Review {
            merchant: own("merchantId")?,
            reason: own("reason")?,
        },
        "tell" => Errand::Tell {
            merchant: own("merchantId")?,
            kind: own("kind")?,
            till: maybe("tillId"),
            about: maybe("paymentId").or_else(|| maybe("noticeId")),
        },
        "relation" => Errand::Relation {
            party: own("partyId")?,
            shop: own("shopId")?,
            held: due.get("held").and_then(Value::as_bool).ok_or(DAMAGED)?,
        },
        "dispute" => {
            let papers = what
                .get("evidence")
                .and_then(Value::as_array)
                .ok_or(DAMAGED)?;
            let papers = papers.iter().filter_map(Value::as_str).map(str::to_owned);
            Errand::Dispute {
                dispute: own("disputeId")?,
                accepted: what
                    .get("accepted")
                    .and_then(Value::as_bool)
                    .ok_or(DAMAGED)?,
                evidence: papers.collect(),
            }
        }
        "close_wallet" => Errand::CloseWallet {
            wallet: own("walletId")?,
        },
        _ => return Err(DAMAGED),
    })
}

impl<O: Outside> MerchantModule<O> {
    async fn due(
        &self,
        ctx: &mut Context,
        what: &'static str,
        at: Instant,
    ) -> Result<Vec<Value>, Fault> {
        let params = (what, At(at), PAGE);
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<Due>(params).await?) })
            })
            .await?;
        let Some(found) = found.and_then(|(rows,)| rows) else {
            return Ok(Vec::new());
        };
        match parse(&found)? {
            Value::Array(rows) => Ok(rows),
            _ => Err(DAMAGED),
        }
    }

    /// One run over everything that is due.
    ///
    /// # Errors
    /// Where the database or the settings do not answer. A single errand that fails does not stop
    /// the others.
    pub async fn tend(&self, ctx: &mut Context) -> Answer<()> {
        self.tended(ctx).await.map_err(|_| Unanswered)
    }

    async fn tended(&self, ctx: &mut Context) -> Result<(), Fault> {
        let mut round = Round::new();
        round.note(self.sweep(ctx).await);
        round.note(self.run_errands(ctx).await);
        round.note(self.register_papers(ctx).await);
        round.note(self.deliver(ctx).await);
        let now = self.clock.now();
        let earlier = At(now).earlier(PATIENCE).0;
        let mut failed = false;
        for due in self.due(ctx, "cards", earlier).await? {
            failed |= self.end_card(ctx, &due).await.is_err();
        }
        for due in self.due(ctx, "wallets", now).await? {
            failed |= self
                .open_shop(ctx, text(&due, "merchantId")?)
                .await
                .is_err();
        }
        for due in self.due(ctx, "refunds", now).await? {
            failed |= self
                .send_refund(ctx, text(&due, "refundId")?)
                .await
                .is_err();
        }
        if failed {
            self.outside.alert("merchant_work_waits").await;
        }
        round.end()
    }

    /// Codes, links, shifts, quotes and deadlines whose time is over.
    async fn sweep(&self, ctx: &mut Context) -> Result<(), Fault> {
        let values = self.values().await?;
        let who = &self.itself();
        let given = json!({
            "page": PAGE, "shiftSeconds": values.shift_seconds, "newSeconds": values.new_seconds,
        });
        for name in ["expire", "end_refunds", "expire_disputes", "forget"] {
            let work = Work {
                name,
                who,
                request: &Value::Null,
                given: &given,
            };
            self.note(ctx, "merchants.Sweep", work).await?;
        }
        Ok(())
    }

    /// Each errand has a name that is the same on every try, so that a lost answer changes nothing.
    pub(crate) async fn run_errands(&self, ctx: &mut Context) -> Result<(), Fault> {
        for due in self.due(ctx, "errands", self.clock.now()).await? {
            let work = errand(&due)?;
            let name = format!("{}/{}", text(&due, "task")?, text(&due, "name")?);
            self.sending("merchants.RunErrand");
            let good = self.outside.errand(&name, &work).await.is_ok();
            let row: i64 = read_id(text(&due, "row")?)?;
            let request = json!({"row": row, "good": good});
            self.itself_does(ctx, "errand_done", (&request, &Value::Null))
                .await?;
        }
        Ok(())
    }

    async fn itself_does(
        &self,
        ctx: &mut Context,
        name: &'static str,
        (request, given): (&Value, &Value),
    ) -> Result<(), Fault> {
        let work = Work {
            name,
            who: &self.itself(),
            request,
            given,
        };
        self.note(ctx, "merchants.Tend", work).await?;
        Ok(())
    }

    /// Notices in their order of time, repeated by the schedule until the shop answers with 2xx
    /// (MER-095).
    async fn deliver(&self, ctx: &mut Context) -> Result<(), Fault> {
        let schedule = self.values().await?.webhook_schedule;
        for due in self.due(ctx, "deliveries", self.clock.now()).await? {
            let notice = Notice {
                id: text(&due, "id")?.to_owned(),
                address: text(&due, "address")?.to_owned(),
                webhook: text(&due, "webhook")?.to_owned(),
                content: text(&due, "content")?.to_owned(),
            };
            self.sending("merchants.DeliverNotice");
            let status = self.outside.deliver(&notice).await.unwrap_or(0);
            let request = json!({
                "id": notice.id, "attempts": number(&due, "attempts")?, "status": status,
                "good": (200..300).contains(&status),
            });
            let given = json!({"schedule": schedule});
            self.itself_does(ctx, "delivered", (&request, &given))
                .await?;
        }
        Ok(())
    }

    /// Looks at the day of every merchant who sells (MER-083), once at the end of each day.
    ///
    /// # Errors
    /// Where an answer does not come; the run is repeated and changes nothing twice.
    pub async fn watch_sales(&self, ctx: &mut Context) -> Answer<()> {
        self.watched(ctx).await.map_err(|_| Unanswered)
    }

    async fn watched(&self, ctx: &mut Context) -> Result<(), Fault> {
        let mut last = String::new();
        loop {
            let after = &*last;
            let page = ctx
                .read_boxed(|tx| {
                    Box::pin(async move {
                        Ok::<_, Fault>(tx.all::<Selling>((after, i64::from(PAGE))).await?)
                    })
                })
                .await?;
            for (merchant,) in &page {
                self.watch_day(ctx, merchant, false).await?;
            }
            match page.into_iter().last() {
                Some((merchant,)) => last = merchant,
                None => return Ok(()),
            }
        }
    }
}

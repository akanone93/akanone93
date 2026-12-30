// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Payment files (`CNX-055`, `CNX-056`): the waiting requests of an operation with `way: file`
//! leave together, each once, under a name that stands for exactly their content.

use kit_contract::Refusal;
use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};

use crate::answer::{Outcome, Sent};
use crate::classify::Passing;
use crate::fault::{Fault, refusal};
use crate::module::ConnectorModule;
use crate::outside::{Exchange, Reply};
use crate::queries::{AddOutgoing, FileRequests, Outgoing, PaymentDaily, SentFile};
use crate::{ConnectorAnswerClass as Class, ConnectorError};

/// The most requests of one file.
const MOST: i64 = 500;

/// A written file is taken, not executed: its statement or payment status decides later.
fn written(mut reply: Reply) -> Reply {
    if reply.class == Class::Done {
        reply.class = Class::Accepted;
    }
    reply
}

impl ConnectorModule {
    /// Writes and sends the payment files of a connector. The composition root calls it at the
    /// times of the file calendar.
    ///
    /// # Errors
    /// An unavailable database.
    pub async fn send_files(
        &self,
        ctx: &mut Context,
        connector: &str,
    ) -> Result<(), Refusal<ConnectorError>> {
        self.files_sent(ctx, connector).await.map_err(refusal)
    }

    async fn files_sent(&self, ctx: &mut Context, connector: &str) -> Result<(), Fault> {
        if !self.payment_day(ctx, connector).await? {
            return Ok(());
        }
        let operations = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.all::<Outgoing>((connector,)).await?) })
        });
        for (operation,) in operations.await? {
            self.one_file(ctx, connector, &operation).await?;
        }
        Ok(())
    }

    /// Whether payment files leave today (`connector.fileCalendar`).
    async fn payment_day(&self, ctx: &mut Context, connector: &str) -> Result<bool, Fault> {
        let daily = ctx.read_boxed(|rx| {
            Box::pin(async move {
                let found = rx.optional::<PaymentDaily>((connector,)).await?;
                Ok::<_, Fault>(found.is_some())
            })
        });
        if daily.await? {
            return Ok(true);
        }
        let today = self.0.clock.now().to_string();
        let today = today.get(..10).ok_or(Fault::Damaged)?;
        self.business_day(ctx, connector, "payment_file", today)
            .await
    }

    async fn one_file(
        &self,
        ctx: &mut Context,
        connector: &str,
        operation: &str,
    ) -> Result<(), Fault> {
        let now = self.now();
        let waiting = ctx.read_boxed(|rx| {
            Box::pin(async move {
                let key = (connector, operation, now, MOST);
                Ok::<_, Fault>(rx.all::<FileRequests>(key).await?)
            })
        });
        let Some(program) = self.ports().program(connector) else {
            return Ok(());
        };
        let mut lines: Vec<(RowId, Exchange)> = Vec::new();
        let mut longest = core::time::Duration::ZERO;
        // Each request is checked and recorded as a single one is, before the file leaves.
        for (id,) in waiting.await? {
            let Some(ready) = self.prepare(ctx, id).await? else {
                continue;
            };
            if self
                .record(ctx, id, ready.order.as_ref(), &ready.exchange)
                .await?
            {
                longest = longest.max(ready.timeout);
                lines.push((id, ready.exchange));
            }
        }
        if lines.is_empty() {
            return Ok(());
        }
        let name = self.file_name(operation, &lines);
        self.prepared(ctx, connector, operation, &name, lines.len())
            .await?;
        let exchanges = lines.iter().map(|(_, e)| e.clone()).collect();
        let send = program.put_file(connector.to_owned(), name.clone(), exchanges);
        let answered = tokio::time::timeout(longest, send).await;
        // An answer that does not name every line is no answer at all.
        let replies = answered
            .as_ref()
            .map(|r| r.clone().filter(|r| r.len() == lines.len()));
        let mut taken = true;
        for (place, (id, exchange)) in lines.iter().enumerate() {
            let attempt = Sent {
                call: *id,
                enquiry: false,
                number: exchange.attempt,
            };
            let outcome = match &replies {
                Ok(replies) => Outcome::Answer(
                    replies
                        .as_ref()
                        .and_then(|r| r.get(place).cloned())
                        .map(written),
                ),
                Err(_) => Outcome::Silence,
            };
            taken &= self.settle(ctx, attempt, outcome).await? == Class::Accepted;
        }
        if taken {
            self.sent(ctx, connector, &name).await?;
        }
        Ok(())
    }

    /// The same requests with the same content give the same name, and so the same file.
    fn file_name(&self, operation: &str, lines: &[(RowId, Exchange)]) -> String {
        let parts: Vec<String> = lines
            .iter()
            .flat_map(|(_, line)| {
                let content = line.content.iter().map(|p| p.reveal_for(&Passing).as_str());
                core::iter::once(line.request_key.as_str()).chain(content)
            })
            .map(|part| format!("{}:{part}", part.len()))
            .collect();
        let hash = self.content_hash(parts.iter().map(String::as_str));
        format!("{operation}-{}", hash.get(..32).unwrap_or(&hash))
    }

    async fn prepared(
        &self,
        ctx: &mut Context,
        connector: &str,
        operation: &str,
        name: &str,
        lines: usize,
    ) -> Result<(), Fault> {
        let id = self.new_row();
        let lines = i64::try_from(lines).map_err(|_| Fault::Damaged)?;
        let boundary = Boundary::new("connector.Prepared", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.SendFile"), |tx| {
            Box::pin(async move {
                let row = (id, connector, operation, name, lines);
                Ok::<_, Fault>(tx.run::<AddOutgoing>(row).await?)
            })
        });
        done.await.map(drop)
    }

    async fn sent(&self, ctx: &mut Context, connector: &str, name: &str) -> Result<(), Fault> {
        let now = self.now();
        let boundary = Boundary::new("connector.Sent", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.SendFile"), |tx| {
            Box::pin(
                async move { Ok::<_, Fault>(tx.run::<SentFile>((connector, name, now)).await?) },
            )
        });
        done.await.map(drop)
    }
}

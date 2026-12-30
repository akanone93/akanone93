// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The results of payments made over USSD (PMT-071).

use crate::fault::Fault;
use crate::module::PaymentModule;
use crate::ports::Outside;
use crate::queries::{ResultTold, UntoldResults};
use crate::records::uuid;
use crate::tokens::NAME;
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};

impl<O: Outside> PaymentModule<O> {
    /// The results of payments over USSD that have ended, each once (PMT-071). A message that
    /// cannot be sent is tried at the next call.
    pub(crate) async fn send_results(&self, ctx: &mut Context, limit: i64) -> Result<(), Fault> {
        let waiting = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<UntoldResults>((limit,)).await?) })
            })
            .await?;
        for (id, party, state) in waiting {
            let purchase = uuid(*id.as_bytes())?;
            let key = self.keys.short("result", &[id.as_bytes()]);
            let paid = state == "succeeded";
            let sent = self
                .outside
                .payment_result(&party, purchase.as_str(), paid, key);
            if sent.await.is_ok() {
                self.boundaries.step_boundary(Boundary::new(
                    NAME,
                    "send_results",
                    Moment::BeforeChange,
                ));
                ctx.transaction_boxed(Cause::operation(NAME), |tx| {
                    Box::pin(async move { Ok::<_, Fault>(tx.run::<ResultTold>((id,)).await?) })
                })
                .await?;
            }
        }
        Ok(())
    }
}

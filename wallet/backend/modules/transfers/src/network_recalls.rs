// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The recall of a payment that left the institution (`TRF-073`): `payment_network` is asked
//! to return it. The recall is stored first and asked again until the network took it.

use kit_db::{Cause, Context};

use crate::fault::Fault;
use crate::queries::{AddRecallSent, NetworkRecallsDue};
use crate::{Outside, TransferModule, TransferRefusal};
use kit_flow::{Boundary, Moment};

/// The smallest recall ID, where the job starts.
const START: &str = "00000000-0000-0000-0000-000000000000";

impl<O: Outside> TransferModule<O> {
    /// Asks the network for the recalls from `from` on that it has not taken; `only` limits
    /// this to that one.
    async fn ask_network(
        &self,
        ctx: &mut Context,
        from: &str,
        page: i64,
        only: bool,
    ) -> Result<Option<String>, Fault> {
        let due = ctx
            .read_boxed(|rx| Box::pin(rx.all::<NetworkRecallsDue>((from, page))))
            .await?;
        let mut last = None;
        for (id, movement, reason) in due {
            if only && id != from {
                break;
            }
            // Silent or refusing: nothing is stored and the job asks again.
            if let Ok(true) = self.outside.request_return(&id, &movement, &reason).await {
                let sent = id.as_str();
                self.boundaries.step_boundary(Boundary::new(
                    "transfer.RecallSent",
                    "ask_network",
                    Moment::BeforeChange,
                ));
                ctx.transaction_boxed(Cause::operation("transfer.RecallSent"), |tx| {
                    Box::pin(async move {
                        tx.run::<AddRecallSent>((sent,)).await?;
                        Ok::<_, Fault>(())
                    })
                })
                .await?;
            }
            last = Some(id);
        }
        Ok(last)
    }

    /// Asks the network for one recall, if it has not taken it yet.
    pub(crate) async fn ask_network_for(&self, ctx: &mut Context, id: &str) -> Result<(), Fault> {
        self.ask_network(ctx, id, 1, true).await.map(drop)
    }

    /// The job for the recalls that the network has not taken: up to `page` of them after
    /// `after`, nothing at the start. Returns the last one tried; nothing at the end.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn send_network_recalls(
        &self,
        ctx: &mut Context,
        after: Option<&str>,
        page: u16,
    ) -> Result<Option<String>, TransferRefusal> {
        let from = after.unwrap_or(START);
        // The one seen last comes first again while the network has not taken it.
        let page = i64::from(page).saturating_add(1);
        let last = self.ask_network(ctx, from, page, false).await?;
        Ok(last.filter(|last| Some(last.as_str()) != after))
    }
}

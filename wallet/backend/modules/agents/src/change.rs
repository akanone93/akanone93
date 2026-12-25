// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One change in one transaction with its key: the first answer again, or the work and its
//! answer kept together.

use kit_db::{Cause, Context, Tx, Work};
use kit_flow::{Boundaries, Boundary, Moment};

use crate::fault::Fault;

/// Commits the work of one operation. The work may run again after a conflict.
pub(crate) async fn commit<'env, A, F>(
    boundaries: &Boundaries,
    ctx: &mut Context,
    name: &'static str,
    work: F,
) -> Result<A, Fault>
where
    F: for<'t> FnMut(&'t mut Tx<'env>) -> Work<'t, A, Fault> + Send,
{
    boundaries.step_boundary(Boundary::new(name, "store", Moment::BeforeChange));
    ctx.transaction_boxed(Cause::operation(name), work).await
}

/// The work only borrows and has no effect outside.
macro_rules! change {
    ($module:expr, $ctx:ident, $once:ident, $name:literal, $tx:ident => $work:block) => {{
        let once = &$once;
        crate::change::commit(&$module.boundaries, $ctx, $name, |$tx| {
            Box::pin(async move {
                if let Some(first) = once.take($tx).await? {
                    return Ok(first);
                }
                let answer = $work;
                once.keep($tx, &answer).await?;
                Ok(answer)
            })
        })
        .await
    }};
}

pub(crate) use change;

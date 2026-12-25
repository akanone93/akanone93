// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One change in one transaction with its key: the first answer again, or the work and its
//! answer kept together.

/// The work may run again after a conflict: it only borrows and has no effect outside.
macro_rules! change {
    ($module:expr, $ctx:ident, $once:ident, $name:literal, $tx:ident => $work:block) => {{
        $module.boundaries.step_boundary(kit_flow::Boundary::new(
            $name,
            "store",
            kit_flow::Moment::BeforeChange,
        ));
        let once = &$once;
        $ctx.transaction_boxed(kit_db::Cause::operation($name), |$tx| {
            Box::pin(async move {
                if let Some(first) = once.take($tx).await? {
                    return Ok::<_, crate::fault::Fault>(first);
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

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Restrictions that the provider states (wallets.md §3.2, §15.2). They stand beside ours, so
//! the stricter of both counts. A missing one lifts nothing: only the signed statement of the
//! connector ends a restriction of the source `provider`, and never one of another source.

use kit_contract::Code;
use kit_db::{Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::WalletId;

use super::steps::FLOW;
use super::{Connected, RemoteBalance};
use crate::queries::ProviderRestrictions;
use crate::{Fault, Restriction, WalletRestrictionSide, WalletRestrictionSource};

impl Connected {
    /// The present state of a wallet at the provider, after what it blocks or has lifted is
    /// taken over. Nothing when no answer for this wallet came.
    pub(crate) async fn live(
        &self,
        ctx: &mut Context,
        wallet: WalletId,
        reference: &str,
    ) -> Result<Option<RemoteBalance>, Fault> {
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "read balance", Moment::BeforeSending));
        let live = self.bank.balance(reference).await;
        let Some(live) = live.filter(|b| b.wallet_ref == reference) else {
            return Ok(None);
        };
        // A statement of another wallet or another reading is none.
        let lifted = live.lifted.as_deref().and_then(|s| self.bank.lifting(s));
        let lifted = lifted.is_some_and(|(of, at)| of == reference && at == live.as_of);
        let blocked = live.blocked;
        let service = self.clone();
        self.commit(ctx, "restrictions", move |tx| {
            let service = service.clone();
            Box::pin(async move {
                let row = RowId::new(wallet.to_bytes());
                let active = tx.all::<ProviderRestrictions>((row,)).await?;
                if let Some(side) = blocked {
                    if !active.iter().any(|(_, known)| known == side.code()) {
                        let new = service.stated(wallet, side)?;
                        service.wallets.restrict(tx, &new).await?;
                    }
                } else if lifted {
                    for (id, _) in active {
                        let id = crate::moved::uuid_text(&id)?;
                        let source = WalletRestrictionSource::Provider;
                        service
                            .wallets
                            .lift(tx, &id, source, "provider", None)
                            .await?;
                    }
                }
                Ok(())
            })
        })
        .await?;
        Ok(Some(live))
    }

    fn stated(&self, wallet: WalletId, side: WalletRestrictionSide) -> Result<Restriction, Fault> {
        let mut id = [0; 16];
        self.wallets.random.fill(&mut id);
        // A UUID of version 7: the time of the clock, then random bytes.
        let millis = self.wallets.clock.now().unix_millis().to_be_bytes();
        for (to, from) in id.iter_mut().zip(millis.iter().skip(2)) {
            *to = *from;
        }
        let [_, _, _, _, _, _, version, _, variant, ..] = &mut id;
        *version = (*version & 0x0f) | 0x70;
        *variant = (*variant & 0x3f) | 0x80;
        let code = |text| Code::parse(text).map_err(|_| Fault::Damaged("code"));
        Ok(Restriction {
            id: crate::moved::uuid_text(&RowId::new(id))?,
            wallet_id: wallet,
            source: WalletRestrictionSource::Provider,
            side,
            amount: None,
            reason_code: code("provider")?,
            reason_class: code("provider")?,
            order_ref: None,
            ends_at: None,
            review_on: None,
            set_by: "provider".to_owned(),
        })
    }
}

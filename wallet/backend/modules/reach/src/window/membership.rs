// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Joining and leaving a window (`reach.md` §3.2, `RCH-076`, `RCH-077`).

use aws_lc_rs::digest::{SHA256, digest};
use kit_contract::{Admitted, Code, Declared, Refusal};
use kit_db::{Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::PartyId;

use super::books::approved;
use crate::fault::{Fault, refusal};
use crate::once::Once;
use crate::preferences::{own, row_of};
use crate::queries::{JoinWindow, LockParty, ReadMember, SetMember};
use crate::settings::{Offering, WindowProduct, WindowSettings};
use crate::tell::tell;
use crate::{
    GetWindowOfferResponse, LeaveWindowRequest, LeaveWindowResponse, ReachError, ReachEvent,
    ReachModule, ReachWindowChanged, ReachWindowProduct, ReachWindowState, SwitchWindowRequest,
    SwitchWindowResponse, op,
};

/// The version of the terms of a window: its approved products with their contracts, approval
/// documents and blocked categories, in letters.
fn terms(window: &str, settings: &WindowSettings) -> String {
    let mut written = String::new();
    let of_window = settings.products.iter().filter(|p| p.window == window);
    for product in of_window.filter(|p| approved(p, settings.today)) {
        let approval = product.approval.as_ref();
        let (reference, date, expiry) = approval.map_or_else(Default::default, |a| {
            (
                a.reference.clone(),
                a.date.to_string(),
                a.expiry.to_string(),
            )
        });
        let parts = [
            &*product.code,
            product.contract.code(),
            &reference,
            &date,
            &expiry,
            &product.blocked_categories.join(","),
        ];
        written.push_str(&parts.join("\u{1f}"));
        written.push('\u{1e}');
    }
    let hash = digest(&SHA256, written.as_bytes());
    let letter = |n: u8| char::from(b'a'.saturating_add(n));
    let half = hash.as_ref().iter().take(16);
    half.flat_map(|b| [letter(b >> 4), letter(b & 15)])
        .collect()
}

fn code(text: &str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| Fault::Damaged("code"))
}

fn offered(
    product: &WindowProduct,
    settings: &WindowSettings,
) -> Result<ReachWindowProduct, Fault> {
    let reference = product.approval.as_ref().map_or("", |a| &a.reference);
    Ok(ReachWindowProduct {
        product_code: code(&product.code)?,
        contract_type: product.contract,
        approval_ref: code(reference)?,
        window_code: code(&product.window)?,
        terms: code(&terms(&product.window, settings))?,
    })
}

impl ReachModule {
    /// The products that may be sold today, each with its approval document.
    fn offer(&self) -> Result<GetWindowOfferResponse, Fault> {
        let settings = self.settings_of_window()?;
        if settings.offering == Offering::Off {
            return Err(GeneralError::FeatureDisabled.into());
        }
        let sold = settings.products.iter();
        let products = sold
            .filter(|p| approved(p, settings.today))
            .map(|p| offered(p, &settings))
            .collect::<Result<Vec<_>, _>>()?;
        if products.is_empty() {
            return Err(ReachError::ContractApprovalMissing.into());
        }
        Ok(GetWindowOfferResponse { products })
    }

    pub(crate) fn window_offer(&self) -> Result<GetWindowOfferResponse, Refusal<ReachError>> {
        self.offer().map_err(refusal)
    }

    async fn announce(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        window: &str,
        state: ReachWindowState,
    ) -> Result<(), Fault> {
        let event = ReachEvent::WindowChanged(ReachWindowChanged {
            party_id: party,
            window: code(window)?,
            state,
        });
        tell(tx, &party.to_string(), event).await
    }

    async fn join(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        request: &SwitchWindowRequest,
    ) -> Result<SwitchWindowResponse, Fault> {
        let settings = self.settings_of_window()?;
        if settings.offering != Offering::Window {
            return Err(GeneralError::FeatureDisabled.into());
        }
        let window = request.window_code.as_str();
        let sold = settings.products.iter().filter(|p| p.window == window);
        if sold.clone().next().is_none() {
            return Err(GeneralError::NotFound.into());
        }
        if !sold.clone().any(|p| approved(p, settings.today)) {
            return Err(ReachError::ContractApprovalMissing.into());
        }
        if request.terms.as_str() != terms(window, &settings) {
            return Err(GeneralError::ChangedMeanwhile.into());
        }
        let answer = SwitchWindowResponse {
            state: ReachWindowState::Member,
        };
        let row = lock(tx, party).await?;
        if let Some((joined, state)) = tx.optional::<ReadMember>((row,)).await? {
            if state != "none" && joined != window {
                let products = vec![code(&joined)?];
                return Err(ReachError::WindowSwitchBlocked { products }.into());
            }
            if state == "member" {
                return Ok(answer);
            }
        }
        let bearing = self.portfolio.interest_bearing(tx, party).await?;
        let products = bearing.ok_or_else(unknown)?;
        if !products.is_empty() {
            return Err(ReachError::WindowSwitchBlocked { products }.into());
        }
        tx.run::<JoinWindow>((row, window, "member")).await?;
        self.announce(tx, party, window, ReachWindowState::Member)
            .await?;
        Ok(answer)
    }

    /// Moves a person who leaves as far as the open products allow. The row is locked.
    async fn depart(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        window: Option<&str>,
    ) -> Result<ReachWindowState, Fault> {
        let row = lock(tx, party).await?;
        let found = tx.optional::<ReadMember>((row,)).await?;
        let Some((joined, state)) = found else {
            return Ok(ReachWindowState::None);
        };
        if state == "none" || window.is_some_and(|wanted| wanted != joined) {
            return Ok(ReachWindowState::None);
        }
        let open = self.portfolio.window_products(tx, party, &joined).await?;
        let open = open.ok_or_else(unknown)?;
        if state == "member" {
            tx.run::<SetMember>((row, "leaving")).await?;
        }
        let now = if open.is_empty() {
            tx.run::<SetMember>((row, "none")).await?;
            ReachWindowState::None
        } else {
            ReachWindowState::Leaving
        };
        if state == "member" || now == ReachWindowState::None {
            self.announce(tx, party, &joined, now).await?;
        }
        Ok(now)
    }

    /// Ends the membership of a person who is leaving once no product of the window remains
    /// open. Whoever closes such a product calls this in its transaction.
    ///
    /// # Errors
    /// The open products cannot be told.
    pub async fn settle_leaving(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
    ) -> Result<(), Refusal<ReachError>> {
        let row = row_of(party);
        let found = tx.optional::<ReadMember>((row,)).await;
        let found = found.map_err(|e| refusal(e.into()))?;
        if found.is_some_and(|(_, state)| state == "leaving") {
            self.depart(tx, party, None).await.map_err(refusal)?;
        }
        Ok(())
    }

    /// Refuses a product with interest for a person in a window. Whoever opens a product calls
    /// this in its transaction: it holds the window of the person until that transaction ends.
    ///
    /// # Errors
    /// `NotAllowed` for interest while the person is in a window or leaving it.
    pub async fn may_open(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        bears_interest: bool,
    ) -> Result<(), Refusal<ReachError>> {
        let row = lock(tx, party).await.map_err(refusal)?;
        let found = tx.optional::<ReadMember>((row,)).await;
        let found = found.map_err(|e| refusal(e.into()))?;
        if bears_interest && found.is_some_and(|(_, state)| state != "none") {
            return Err(GeneralError::NotAllowed.into());
        }
        Ok(())
    }
}

fn unknown() -> Fault {
    GeneralError::DependencyUnavailable {
        after: core::time::Duration::from_secs(1),
    }
    .into()
}

async fn lock(tx: &mut Tx<'_>, party: PartyId) -> Result<RowId, Fault> {
    let row = row_of(party);
    tx.optional::<LockParty>((row,)).await?;
    Ok(row)
}

/// The window of a person for the preferences; nothing outside one.
pub(crate) async fn window_of(ctx: &mut Context, party: RowId) -> Result<Option<Code>, Fault> {
    let found = ctx
        .read_boxed(|rx| Box::pin(async move { rx.optional::<ReadMember>((party,)).await }))
        .await?;
    let found = found.filter(|(_, state)| state != "none");
    found.map(|(window, _)| code(&window)).transpose()
}

/// The person who switches: a customer for themselves, never somebody who acts for one.
fn customer<O: Declared>(admitted: &Admitted<O>) -> Result<PartyId, Fault> {
    if admitted.principal().acting_for().is_some() {
        return Err(GeneralError::NotAllowed.into());
    }
    own(admitted)
}

async fn switch_once(
    module: &ReachModule,
    tx: &mut Tx<'_>,
    admitted: &Admitted<op::SwitchWindow>,
    request: &SwitchWindowRequest,
) -> Result<SwitchWindowResponse, Fault> {
    let party = customer(admitted)?;
    let (key, first) = Once::take(tx, admitted, request).await?;
    if let Some(first) = first {
        return Ok(first);
    }
    let answer = module.join(tx, party, request).await?;
    key.keep(tx, &answer).await?;
    Ok(answer)
}

async fn leave_once(
    module: &ReachModule,
    tx: &mut Tx<'_>,
    admitted: &Admitted<op::LeaveWindow>,
    request: &LeaveWindowRequest,
) -> Result<LeaveWindowResponse, Fault> {
    let party = customer(admitted)?;
    let (key, first) = Once::take(tx, admitted, request).await?;
    if let Some(first) = first {
        return Ok(first);
    }
    let window = Some(request.window_code.as_str());
    let state = module.depart(tx, party, window).await?;
    let answer = LeaveWindowResponse { state };
    key.keep(tx, &answer).await?;
    Ok(answer)
}

pub(crate) async fn switch(
    module: &ReachModule,
    tx: &mut Tx<'_>,
    admitted: &Admitted<op::SwitchWindow>,
    request: SwitchWindowRequest,
) -> Result<SwitchWindowResponse, Refusal<ReachError>> {
    let answer = switch_once(module, tx, admitted, &request).await;
    answer.map_err(refusal)
}

pub(crate) async fn leave(
    module: &ReachModule,
    tx: &mut Tx<'_>,
    admitted: &Admitted<op::LeaveWindow>,
    request: LeaveWindowRequest,
) -> Result<LeaveWindowResponse, Refusal<ReachError>> {
    let answer = leave_once(module, tx, admitted, &request).await;
    answer.map_err(refusal)
}

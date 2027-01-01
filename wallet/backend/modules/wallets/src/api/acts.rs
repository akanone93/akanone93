// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The changes of the interface. Who acts, who has confirmed and which staff have signed come
//! only from the admitted call, never from the request.

use std::collections::BTreeSet;

use kit_contract::{
    Admitted, Code, Declared, EntityRef, Evidence as Shown, Hash, Module, Principal, UuidText,
};
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{CauseId, PartyId, StaffChangeId, WalletId};

use crate::endings::Ties;
use crate::moved::uuid_text;
use crate::queries::{EvidenceHash, Find, Holders, IsHolder};
use crate::unclaimed::not_proven;
use crate::{
    AnswerInvitationRequest, AnswerInvitationResponse, ClaimRequest, ClaimResponse, CloseRequest,
    CloseResponse, DecideClaimRequest, DecideClaimResponse, Evidence, Fault, HolderChange,
    LiftRestrictionRequest, LiftRestrictionResponse, OpenRequest, OpenResponse, Opening,
    OtherClaim, Proposed, ReactivateRequest, ReactivateResponse, ReleaseEstateRequest,
    ReleaseEstateResponse, ReleaseHandOverRequest, ReleaseHandOverResponse, Restriction,
    SetHoldersRequest, SetHoldersResponse, SetRestrictionRequest, SetRestrictionResponse, TwoStaff,
    WalletClaimDecision, WalletError, WalletInvitationAnswer, WalletKind, WalletPurpose,
    WalletRestrictionSide, WalletRestrictionSource, Wallets,
};

fn refused(reason: &str) -> Fault {
    Code::parse(reason).map_or(Fault::Damaged("reason"), |reason| {
        WalletError::OpeningRefused { reason }.into()
    })
}

fn not_allowed() -> Fault {
    Fault::General(GeneralError::NotAllowed)
}

fn digest(hash: &Hash) -> Result<[u8; 32], Fault> {
    let text = hash.as_str().as_bytes();
    let mut all = [0_u8; 32];
    for (byte, pair) in all.iter_mut().zip(text.chunks(2)) {
        let pair = std::str::from_utf8(pair).map_err(|_| Fault::Damaged("hash"))?;
        *byte = u8::from_str_radix(pair, 16).map_err(|_| Fault::Damaged("hash"))?;
    }
    Ok(all)
}

/// The person who calls, or for whom a module calls with this person's confirmation.
fn person<O: Declared>(admitted: &Admitted<O>) -> Option<PartyId> {
    match admitted.evidence() {
        Shown::Approval(session, _) | Shown::Session(session) => Some(session.party()),
        Shown::HandedOn(party, _) => Some(*party),
        Shown::Nothing | Shown::Staff(_) => None,
    }
}

impl Wallets {
    pub(super) async fn open_for<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        request: &OpenRequest,
    ) -> Result<OpenResponse, Fault> {
        let owner = match (&request.owner_ref, request.party_id) {
            (Some(owner), _) => owner.clone(),
            (None, Some(party)) => kit_contract::EntityRef::parse(&party.to_string())
                .map_err(|_| Fault::invalid("party_id"))?,
            (None, None) => return Err(Fault::invalid("owner_ref")),
        };
        let caller_is_person = admitted.principal().calling_module().is_none();
        if caller_is_person {
            if request.purpose == WalletPurpose::Child {
                // The relation of a guardian cannot be proven from the call.
                return Err(refused("relation"));
            }
            let own = admitted.principal().party().map(|party| party.to_string());
            if own != Some(owner.to_string()) {
                return Err(Fault::not_found());
            }
        }
        let evidence = match admitted.evidence().approval() {
            _ if request.evidence.is_empty() => return Err(refused("evidence")),
            Some(approved) => Evidence {
                class: approved.act().clone(),
                hash: digest(approved.content())?,
                confirmed_by: person(admitted),
            },
            None => {
                let (content, confirmed_by) = handed_on(admitted.principal(), request, &owner)?;
                let hash = tx.optional::<EvidenceHash>((&content,)).await?;
                Evidence {
                    class: Code::parse("pass").map_err(|_| Fault::Damaged("class"))?,
                    hash: hash
                        .and_then(|(hash,)| hash.try_into().ok())
                        .ok_or(Fault::Damaged("hash"))?,
                    confirmed_by,
                }
            }
        };
        let key = admitted.key().ok_or_else(|| Fault::invalid("key"))?;
        let holders = request.holders.iter().map(|one| Proposed {
            party_id: one.party_id,
            right: one.right,
            relation_id: one.relation_id,
        });
        let opening = Opening {
            key: key.clone(),
            kind: request.kind,
            purpose: request.purpose,
            currency: request.currency,
            owner,
            signing: request.signing,
            holders: holders.collect(),
            evidence,
        };
        let opened = self.open(tx, &opening).await?;
        Ok(OpenResponse {
            wallet: self.view(tx, opened.wallet_id).await?,
        })
    }

    /// A dormant wallet is woken by a confirmation of its owner alone (`WAL-063`).
    pub(super) async fn reactivating_for<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        request: &ReactivateRequest,
    ) -> Result<ReactivateResponse, Fault> {
        let party = admitted.principal().party().ok_or_else(not_allowed)?;
        if admitted.evidence().approval().is_none() {
            return Err(not_allowed());
        }
        self.reactivate(tx, request.wallet_id, party).await?;
        Ok(ReactivateResponse {
            wallet: self.view(tx, request.wallet_id).await?,
        })
    }

    /// Who may close beside the request layer: a person only a wallet of their own that is no
    /// wallet of a child, a joint wallet only while no other holder is active, whatever its
    /// `signing` (`WAL-042`); staff with a second signature.
    async fn may_close<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        wallet: kit_ids::WalletId,
    ) -> Result<(), Fault> {
        let principal = admitted.principal();
        if principal.calling_module().is_some() {
            return Ok(());
        }
        if let Some(signed) = admitted.evidence().signed() {
            return signed.second().map(|_| ()).ok_or_else(not_allowed);
        }
        let party = principal.party().ok_or_else(not_allowed)?;
        let found = tx
            .optional::<Find>((&[RowId::new(wallet.to_bytes())],))
            .await?;
        let (id, _, purpose, owner, _, _, _, _, _) = found.ok_or_else(Fault::not_found)?;
        let name = party.to_string();
        if owner != name {
            return Err(Fault::not_found());
        }
        if purpose == "child" || admitted.evidence().approval().is_none() {
            return Err(not_allowed());
        }
        // Closing ends the right of every holder, and one person cannot end another's.
        if purpose == "joint" {
            let holders = tx.all::<Holders>((id,)).await?;
            let another = holders
                .iter()
                .any(|(holder, _, _, state, _, _)| *holder != name && state == "active");
            if another {
                return Err(WalletError::HolderApprovalMissing.into());
            }
        }
        Ok(())
    }

    pub(super) async fn closing_for<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        request: &CloseRequest,
        ties: &Result<Ties, GeneralError>,
    ) -> Result<CloseResponse, Fault> {
        self.may_close(tx, admitted, request.wallet_id).await?;
        let ties = ties.as_ref().map_err(|error| Fault::General(*error))?;
        let etag = request.etag.as_str().parse::<i64>();
        let etag = etag.map_err(|_| Fault::General(GeneralError::ChangedMeanwhile))?;
        self.close(tx, request.wallet_id, etag, &request.reason_code, ties)
            .await?;
        Ok(CloseResponse {
            wallet: self.view(tx, request.wallet_id).await?,
        })
    }

    pub(super) async fn invitation_for<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        request: &AnswerInvitationRequest,
    ) -> Result<AnswerInvitationResponse, Fault> {
        let party = admitted.principal().party().ok_or_else(not_allowed)?;
        let accept = request.answer == WalletInvitationAnswer::Accept;
        self.answer_invitation(tx, request.wallet_id, party, accept)
            .await?;
        Ok(AnswerInvitationResponse {
            wallet: self.view(tx, request.wallet_id).await?,
        })
    }

    pub(super) async fn holders_for<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        request: &SetHoldersRequest,
    ) -> Result<SetHoldersResponse, Fault> {
        let party = admitted.principal().party().ok_or_else(not_allowed)?;
        let held = tx
            .optional::<IsHolder>((RowId::new(request.wallet_id.to_bytes()), &party.to_string()))
            .await?;
        if held.is_none() {
            return Err(Fault::not_found());
        }
        let etag = request.etag.as_str().parse::<i64>();
        let etag = etag.map_err(|_| Fault::General(GeneralError::ChangedMeanwhile))?;
        let nobody = request.no_other_holder.unwrap_or(false);
        if nobody && !request.holders.is_empty() {
            return Err(Fault::invalid("no_other_holder"));
        }
        let holders: Vec<Proposed> = request
            .holders
            .iter()
            .map(|one| Proposed {
                party_id: one.party_id,
                right: one.right,
                relation_id: one.relation_id,
            })
            .collect();
        let wallet = request.wallet_id;
        let change = if nobody {
            HolderChange::NoOther
        } else {
            HolderChange::Listed(holders)
        };
        let waiting_for = self
            .set_holders(tx, wallet, party, etag, &change, request.signing)
            .await?;
        Ok(SetHoldersResponse {
            wallet: self.view(tx, wallet).await?,
            holders: self.holders_of(tx, wallet).await?,
            waiting_for,
        })
    }

    pub(super) async fn restriction_for<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        request: &SetRestrictionRequest,
    ) -> Result<SetRestrictionResponse, Fault> {
        if request.starts_at.is_some() {
            return Err(Fault::invalid("starts_at"));
        }
        let principal = admitted.principal();
        if let Some(module) = principal.calling_module()
            && request.source == WalletRestrictionSource::Service
        {
            let id = RowId::new(request.wallet_id.to_bytes());
            let kind = WalletKind::of(&self.find(tx, id).await?.kind);
            if kind.and_then(opener) != Some(module) {
                return Err(not_allowed());
            }
        }
        let set_by = match (principal.calling_module(), principal.staff_id()) {
            (Some(module), _) if module_sets(module, request) => module.name().to_owned(),
            (None, Some(staff)) if staff_sets(request.source) => staff.to_string(),
            _ => return Err(not_allowed()),
        };
        let id = CauseId::new(&*self.clock, &*self.random);
        let new = Restriction {
            id: uuid_text(&RowId::new(id.to_bytes()))?,
            wallet_id: request.wallet_id,
            source: request.source,
            side: request.side,
            amount: request.amount,
            reason_code: request.reason_code.clone(),
            reason_class: request.reason_class.clone(),
            order_ref: request.order_ref.clone(),
            ends_at: request.ends_at,
            review_on: request.review_on.map(|day| day.to_string()),
            set_by,
        };
        self.restrict(tx, &new).await?;
        let stored = kit_db::IdempotencyKey::parse(new.id.as_str()).map_err(Fault::General)?;
        let found = self.restriction_by_id(tx, stored.row()).await?;
        Ok(SetRestrictionResponse {
            restriction: found.shown,
            wallet: self.view(tx, request.wallet_id).await?,
        })
    }

    pub(super) async fn lifting_for<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        request: &LiftRestrictionRequest,
    ) -> Result<LiftRestrictionResponse, Fault> {
        let id: &UuidText = &request.restriction_id;
        let stored = kit_db::IdempotencyKey::parse(id.as_str()).map_err(Fault::General)?;
        let found = self.restriction_by_id(tx, stored.row()).await?;
        let source = found.source;
        let principal = admitted.principal();
        let (by, two) = match (principal.calling_module(), admitted.evidence().signed()) {
            // Only the module that set it, and never what people have to release.
            (Some(module), _) if found.set_by == module.name() && !staff_sets(source) => {
                (module.name().to_owned(), None)
            }
            (None, Some(signed)) if staff_sets(source) => {
                let second = signed.second();
                let second = second.ok_or(WalletError::RestrictionOfOtherSource)?;
                let two = TwoStaff {
                    first: signed.staff(),
                    second,
                    change: StaffChangeId::new(&*self.clock, &*self.random),
                };
                (signed.staff().to_string(), Some(two))
            }
            _ => return Err(WalletError::RestrictionOfOtherSource.into()),
        };
        self.lift(tx, id, source, &by, two).await?;
        let found = self.restriction_by_id(tx, stored.row()).await?;
        let wallet = found.shown.wallet_id;
        Ok(LiftRestrictionResponse {
            restriction: found.shown,
            wallet: self.view(tx, wallet).await?,
        })
    }

    /// The owner claims with an own confirmation (`WAL-065`).
    pub(super) async fn claiming_for<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        request: &ClaimRequest,
    ) -> Result<ClaimResponse, Fault> {
        let party = admitted.principal().party().ok_or_else(not_allowed)?;
        if admitted.evidence().approval().is_none() {
            return Err(not_allowed());
        }
        self.claim(tx, &request.item_id, request.receiver_id, party, None)
            .await?;
        Ok(ClaimResponse {
            item: self.unclaimed_item(tx, &request.item_id).await?,
        })
    }

    /// Somebody else than the owner: documents and two staff (`WAL-065`). A receiver outside
    /// the wallets cannot be checked and is refused.
    pub(super) async fn deciding_for<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        request: &DecideClaimRequest,
    ) -> Result<DecideClaimResponse, Fault> {
        let signed = admitted.evidence().signed().ok_or_else(not_allowed)?;
        if request.decision == WalletClaimDecision::Accept {
            let second = signed.second().filter(|second| *second != signed.staff());
            let (Some(second), false) = (second, request.documents.is_empty()) else {
                return Err(not_proven());
            };
            let receiver = WalletId::parse(request.receiver_ref.as_str());
            let receiver = receiver.map_err(|_| Fault::General(GeneralError::FeatureDisabled))?;
            let other = OtherClaim {
                decided: signed.staff(),
                second,
                documents: request.documents.clone(),
            };
            let claimant = request.claimant_id;
            self.claim(tx, &request.item_id, receiver, claimant, Some(&other))
                .await?;
        }
        Ok(DecideClaimResponse {
            item: self.unclaimed_item(tx, &request.item_id).await?,
        })
    }

    /// The shares of an estate with two signatures (`WAL-071`).
    pub(super) async fn releasing_estate_for<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        request: &ReleaseEstateRequest,
    ) -> Result<ReleaseEstateResponse, Fault> {
        let signed = admitted.evidence().signed().ok_or_else(not_allowed)?;
        let second = signed.second().ok_or_else(not_allowed)?;
        let id = self
            .release_estate(
                tx,
                request.party_id,
                &request.shares,
                &request.documents,
                signed.staff(),
                second,
            )
            .await?;
        Ok(ReleaseEstateResponse {
            estate: self.estate(tx, &id).await?,
        })
    }

    pub(super) async fn releasing_for<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        request: &ReleaseHandOverRequest,
    ) -> Result<ReleaseHandOverResponse, Fault> {
        let signed = admitted.evidence().signed().ok_or_else(not_allowed)?;
        let second = signed.second().ok_or_else(not_allowed)?;
        let (list_id, amounts) = self
            .release_hand_over(
                tx,
                &request.item_ids,
                &request.authority_ref,
                signed.staff(),
                second,
            )
            .await?;
        Ok(ReleaseHandOverResponse { list_id, amounts })
    }
}

/// The sources that a person of the staff sets and that two release (§15.2).
const fn staff_sets(source: WalletRestrictionSource) -> bool {
    matches!(
        source,
        WalletRestrictionSource::Staff
            | WalletRestrictionSource::Risk
            | WalletRestrictionSource::Order
    )
}

/// The module that opens wallets of this kind (§15.1); none where a person opens them or the
/// document names no module.
/// Who opens a wallet of this kind and purpose for somebody else (wallets.md §15.1).
const fn opens(request: &OpenRequest) -> Option<Module> {
    match (request.kind, request.purpose) {
        (WalletKind::Customer, WalletPurpose::Main) => Some(Module::Onboarding),
        (WalletKind::Pot, WalletPurpose::Goal) | (WalletKind::Group, WalletPurpose::Group) => {
            Some(Module::Savings)
        }
        (WalletKind::AgentFloat, WalletPurpose::Float | WalletPurpose::Deposit) => {
            Some(Module::Agents)
        }
        (WalletKind::Merchant, WalletPurpose::Main) => Some(Module::Merchants),
        (WalletKind::Company, WalletPurpose::Main | WalletPurpose::Extra) => Some(Module::Business),
        _ => None,
    }
}

/// The evidence of an opening by a module that hands on the pass of a person, and who has
/// confirmed it (W-0037, A-01). The request layer has checked the pass again here and that its
/// operation may open a wallet; the word of a program without a pass opens nothing. What the
/// module names beside it is what the person, or two of the staff, have done there, and a hash of
/// it stays with the wallet: the same for every operation that leads to the same opening.
fn handed_on(
    principal: &Principal,
    request: &OpenRequest,
    owner: &EntityRef,
) -> Result<(String, Option<PartyId>), Fault> {
    let missing = || refused("evidence");
    let module = principal.calling_module().ok_or_else(missing)?;
    if principal.pass_operation().is_none() || opens(request) != Some(module) {
        return Err(missing());
    }
    let named: BTreeSet<&str> = request.evidence.iter().map(EntityRef::as_str).collect();
    let count = |prefix: &str| named.iter().filter(|one| one.starts_with(prefix)).count();
    let (staff, applications) = (count("stf_"), count("app_"));
    let person = PartyId::parse(owner.as_str()).ok();
    let (enough, confirmed_by) = match request.kind {
        // Whoever saves confirms it with the own session; nobody opens a goal for another person.
        WalletKind::Pot => (person.is_some() && principal.party() == person, person),
        // The person has accepted the terms in the application that is named.
        WalletKind::Customer => (applications == 1, person),
        WalletKind::AgentFloat => (staff == 2, None),
        // The smallest merchants accept terms; every other one has a contract with the signatures
        // of two (MER-005), never of one.
        WalletKind::Merchant => (staff == 2 || staff == 0, None),
        _ => (true, None),
    };
    if !enough {
        return Err(missing());
    }
    let (kind, purpose) = (request.kind.code(), request.purpose.code());
    let content = serde_json::to_string(&(kind, purpose, owner.as_str(), named));
    Ok((
        content.map_err(|_| Fault::Damaged("evidence"))?,
        confirmed_by,
    ))
}

const fn opener(kind: WalletKind) -> Option<Module> {
    match kind {
        WalletKind::Pot => Some(Module::Savings),
        WalletKind::AgentFloat => Some(Module::Agents),
        WalletKind::Merchant => Some(Module::Merchants),
        WalletKind::Company => Some(Module::Business),
        WalletKind::Customer | WalletKind::Group | WalletKind::Points | WalletKind::Technical => {
            None
        }
    }
}

/// The sources that a module sets (§15.2). Software of `risk` keeps only an amount with an end.
fn module_sets(module: Module, request: &SetRestrictionRequest) -> bool {
    match request.source {
        WalletRestrictionSource::Party
        | WalletRestrictionSource::Guardian
        | WalletRestrictionSource::Dormancy => module == Module::Wallets,
        WalletRestrictionSource::Closing => module == Module::Onboarding,
        WalletRestrictionSource::Service => true,
        WalletRestrictionSource::Risk => {
            module == Module::Risk
                && request.side == WalletRestrictionSide::Amount
                && request.ends_at.is_some()
        }
        WalletRestrictionSource::Staff
        | WalletRestrictionSource::Order
        | WalletRestrictionSource::Provider => false,
    }
}

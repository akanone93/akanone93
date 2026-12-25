// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `identity.RedeemPayerCode`: one code becomes the approval of one action (`IDN-081..083`).
//! Every try is counted for the outlet or merchant, its phone and the payer's number, and the
//! count stays when the answer is a refusal. Unknown, wrong, used and old codes answer alike.

use kit_contract::{Admitted, Halt, Module};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, PartyId};

use crate::codes::{digits, within};
use crate::module::{Fault, Outside, SignIn, row, unanswered};
use crate::payer::{outlet, pays};
use crate::queries::{AddSignal, CountAttempt, EndPayerCodes, LatestPayerCode, LockAccess};
use crate::queries::{LockPayerCode, PayerByScan, RedeemCode, TryPayerCode};
use crate::secrets::{same, to_base64};
use crate::stops::Gives;
use crate::tell::tell;
use crate::{IdentityError, IdentityPayerCodeInput, RedeemPayerCodeRequest};
use crate::{RedeemPayerCodeResponse, op};

const INVALID: Fault = Fault::Refused(IdentityError::PayerCodeInvalid);

/// What the person typed or showed, as its keyed hash, and who it may be.
struct Presented {
    party: Option<PartyId>,
    typed: bool,
    hash: [u8; 32],
    number: Option<[u8; 32]>,
}

/// What was looked up before the change.
struct Known {
    code: RowId,
    pin_allows: bool,
    evidence: Option<Vec<u8>>,
}

/// Who may use a code for what: `movement` where money moves, `agents` for the other
/// purposes, each only for an operation of its own (identity.md §6).
fn entitled(module: Option<Module>, request: &RedeemPayerCodeRequest) -> Result<(), Fault> {
    let money = pays(request.purpose);
    let module = module.filter(|module| {
        *module
            == if money {
                Module::Movement
            } else {
                Module::Agents
            }
    });
    let module = module.ok_or(GeneralError::NotAllowed)?;
    if !module.purposes().contains(&request.operation.as_str()) {
        return Err(GeneralError::NotAllowed.into());
    }
    if !outlet(&request.receiver_id) {
        return Err(Fault::invalid("receiver_id"));
    }
    let positive = request.total.map(|total| total.minor_units() > 0);
    if positive != money.then_some(true) {
        return Err(Fault::invalid("total"));
    }
    Ok(())
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// `identity.RedeemPayerCode`. Commits its own transaction, so that counted tries stay.
    ///
    /// # Errors
    /// `WLT-1400` for an unknown, wrong, used or old code, `WLT-1401` for one that does not
    /// cover the action, `WLT-1430` for a right code while access is not open, `WLT-0009`
    /// beyond the tries of an hour, `WLT-0005` for another caller.
    pub async fn redeem_payer_code(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RedeemPayerCode>,
        request: RedeemPayerCodeRequest,
    ) -> Result<RedeemPayerCodeResponse, Halt<IdentityError>> {
        let module = admitted.principal().calling_module();
        let done = async {
            entitled(module, &request)?;
            self.redeem(ctx, &request).await
        };
        done.await.map_err(|fault| Halt::from(fault.refusal()))
    }

    async fn presented(
        &self,
        ctx: &mut Context,
        input: &IdentityPayerCodeInput,
    ) -> Result<Presented, Fault> {
        Ok(match input {
            IdentityPayerCodeInput::Typed(typed) => {
                let party = self.outside.person_of(&typed.phone).await;
                let number = digits(&typed.phone).as_bytes();
                let hash = party.map(|party| self.digits_hash(party, typed.digits.as_str()));
                Presented {
                    party,
                    typed: true,
                    hash: hash.unwrap_or_default(),
                    number: Some(self.secrets.hash("payer-number", &[number])),
                }
            }
            IdentityPayerCodeInput::Scanned(scan) => {
                let hash = self.scan_hash(scan.as_str());
                let found = ctx
                    .read_boxed(|rx| {
                        Box::pin(async move {
                            rx.optional::<PayerByScan>((&hash[..],))
                                .await
                                .map_err(Fault::from)
                        })
                    })
                    .await?;
                let party = found
                    .map(|(party,)| PartyId::from_bytes(*party.as_bytes()))
                    .transpose()
                    .map_err(|_| Fault::damaged())?;
                Presented {
                    party,
                    typed: false,
                    hash,
                    number: None,
                }
            }
        })
    }

    async fn known_code(&self, ctx: &mut Context, party: PartyId) -> Result<Option<Known>, Fault> {
        let person = row(party.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    rx.optional::<LatestPayerCode>((person,))
                        .await
                        .map_err(Fault::from)
                })
            })
            .await?;
        let Some((code,)) = found else {
            return Ok(None);
        };
        let approval = ApprovalId::from_bytes(*code.as_bytes()).map_err(|_| Fault::damaged())?;
        Ok(Some(Known {
            code,
            pin_allows: self.pin_allows_codes(party).await?,
            evidence: self.outside.approval_evidence(approval).await,
        }))
    }

    async fn redeem(
        &self,
        ctx: &mut Context,
        request: &RedeemPayerCodeRequest,
    ) -> Result<RedeemPayerCodeResponse, Fault> {
        let presented = self.presented(ctx, &request.input).await?;
        let known = match presented.party {
            Some(party) => self.known_code(ctx, party).await?,
            None => None,
        };
        // A stop of the payer spends no code, and the answer says no more than for any other.
        let free = match presented.party {
            Some(party) => {
                let who = (Some(party), None);
                self.may_give(ctx, who, Gives::Access).await.is_ok()
            }
            None => false,
        };
        let receiver = self
            .secrets
            .hash("receiver", &[request.receiver_id.as_str().as_bytes()]);
        let phone = self
            .secrets
            .hash("receiver-phone", &[&request.receiver_device_id.to_bytes()]);
        let limits = (self.settings.phone_attempts, self.settings.number_attempts);
        let (presented, known) = (&presented, known.as_ref());
        self.boundaries.step_boundary(Boundary::new(
            "identity.redeem",
            "redeem 1",
            Moment::BeforeChange,
        ));
        let used = ctx
            .transaction_boxed(Cause::operation("identity.RedeemPayerCode"), |tx| {
                Box::pin(async move {
                    let mut tried = vec![
                        ("receiver", receiver, limits.0),
                        ("receiver_phone", phone, limits.0),
                    ];
                    tried.extend(presented.number.map(|n| ("payer_number", n, limits.1)));
                    // Every try is counted before any answer; the fixed order avoids a knot.
                    let mut over = Ok(());
                    for (kind, key, limit) in tried {
                        let row = tx.optional::<CountAttempt>((kind, &key[..])).await?;
                        over = over.and(within(row.map_or(i32::MAX, |(n,)| n), limit));
                    }
                    let outcome = match (over, presented.party, known) {
                        (Err(limit), ..) => Err(limit),
                        (Ok(()), Some(party), Some(known)) if free => {
                            spend(tx, party, presented, known, request).await?
                        }
                        _ => Err(INVALID),
                    };
                    Ok::<_, Fault>(outcome)
                })
            })
            .await??;
        let (Some(party_id), Some(evidence)) =
            (presented.party, known.and_then(|k| k.evidence.as_deref()))
        else {
            return Err(Fault::damaged());
        };
        Ok(RedeemPayerCodeResponse {
            party_id,
            approval_id: ApprovalId::from_bytes(*used.as_bytes()).map_err(|_| Fault::damaged())?,
            evidence: to_base64(evidence).ok_or_else(Fault::damaged)?,
        })
    }
}

/// Counts a wrong try of the active code and tells the person's history.
async fn wrong(tx: &mut Tx<'_>, code: RowId, person: RowId) -> Result<(), Fault> {
    tx.run::<TryPayerCode>((code,)).await?;
    tx.run::<AddSignal>(("payer_code_refused", person, None, None, None))
        .await?;
    tell(tx).await
}

/// With access and code held: the use of the code, or why not. An `Err` inside keeps the
/// counted tries.
async fn spend(
    tx: &mut Tx<'_>,
    party: PartyId,
    presented: &Presented,
    known: &Known,
    request: &RedeemPayerCodeRequest,
) -> Result<Result<RowId, Fault>, Fault> {
    let person = row(party.to_bytes());
    let access = tx.lock::<LockAccess>(&[person]).await?;
    // A newer code made meanwhile has ended this one.
    let latest = tx.optional::<LatestPayerCode>((person,)).await?;
    let found = tx.lock::<LockPayerCode>(&[known.code]).await?;
    let (Some(found), true) = (found.into_iter().next(), latest == Some((known.code,))) else {
        return Ok(Err(INVALID));
    };
    let (of, purpose, currency, ceiling, receiver, typed, scanned, state, live, ..) = &found;
    let (.., by, action, operation, movement, total) = &found;
    let stored = if presented.typed { typed } else { scanned };
    let active = state == "active";
    if *of != person || !same(stored, &presented.hash) {
        if active && *live {
            wrong(tx, known.code, person).await?;
        }
        return Ok(Err(INVALID));
    }
    if !matches!(access.first(), Some((state,)) if state == "open") {
        return Ok(Err(IdentityError::AccessBlocked.into()));
    }
    let asked_total = request.total.map(kit_money::Money::minor_units);
    let asked_movement = request.movement_id.map(|id| row(id.to_bytes()));
    let receiver_id = request.receiver_id.as_str();
    let action_key = request.action_key.as_str();
    if state == "redeemed" {
        let repeat = by.as_deref() == Some(receiver_id)
            && action.as_deref() == Some(action_key)
            && operation.as_deref() == Some(request.operation.as_str())
            && *movement == asked_movement
            && *total == asked_total
            && known.evidence.is_some();
        return Ok(if repeat { Ok(known.code) } else { Err(INVALID) });
    }
    if !active {
        return Ok(Err(INVALID));
    }
    if !*live || !known.pin_allows {
        tx.run::<EndPayerCodes>((person,)).await?;
        return Ok(Err(INVALID));
    }
    let money = request.total.is_none_or(|total| {
        Some(total.currency().code()) == currency.as_deref() && total.minor_units() <= *ceiling
    });
    let covered = purpose == request.purpose.code()
        && receiver.as_deref().is_none_or(|one| one == receiver_id)
        && money;
    if !covered {
        wrong(tx, known.code, person).await?;
        return Ok(Err(IdentityError::PayerCodeMismatch.into()));
    }
    // Without its evidence the code is not used up.
    if known.evidence.is_none() {
        return Ok(Err(unanswered()));
    }
    let values = (
        known.code,
        receiver_id,
        action_key,
        request.operation.as_str(),
        asked_movement,
        asked_total,
    );
    tx.run::<RedeemCode>(values).await?;
    Ok(Ok(known.code))
}

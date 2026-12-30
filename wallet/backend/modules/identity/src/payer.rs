// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Making and ending a payer code (identity.md §3.6, `IDN-080`). The digits and the random
//! value of the picture follow from a stored random nonce and a key that the database never
//! sees, so that a repeat shows the same code and only hashes of it are kept.

use kit_contract::{Admitted, EntityRef, Halt, Token};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, PartyId};
use kit_money::Money;

use crate::module::{Fault, Outside, SignIn, row, unanswered};
use crate::queries::{AddPayerCode, AddSignal, EndPayerCodes, LockAccess, LockAccessAlone};
use crate::queries::{AnyLimited, LockPayerCode, MadePayerCode};
use crate::secrets::hex;
use crate::session::{Asking, Need};
use crate::tell::tell;
use crate::{CancelPayerCodeRequest, CancelPayerCodeResponse, CreatePayerCodeRequest};
use crate::{
    CreatePayerCodeResponse, IdentityError, IdentityPayerCodePurpose, IdentityPinState, op,
};

/// Whether money moves with a code of this purpose.
pub(crate) const fn pays(purpose: IdentityPayerCodePurpose) -> bool {
    matches!(
        purpose,
        IdentityPayerCodePurpose::CashOut | IdentityPayerCodePurpose::MerchantPayment
    )
}

/// Only an outlet or a merchant can be named as the receiver of a code.
pub(crate) fn outlet(whom: &EntityRef) -> bool {
    whom.as_str().starts_with("agt_") || whom.as_str().starts_with("mer_")
}

/// The 32 bytes of a hash that is written in hexadecimal.
fn unhex(text: &str) -> Option<[u8; 32]> {
    let mut out = [0_u8; 32];
    let pairs = text.as_bytes().chunks(2);
    if text.len() != 64 {
        return None;
    }
    for (to, pair) in out.iter_mut().zip(pairs) {
        *to = u8::from_str_radix(core::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

/// What a code is bound to.
struct Terms {
    purpose: IdentityPayerCodePurpose,
    currency: Option<&'static str>,
    ceiling: i64,
    receiver: Option<String>,
}

fn terms(request: &CreatePayerCodeRequest) -> Result<Terms, Fault> {
    let purpose = request.purpose;
    let money: Option<Money> = request.ceiling;
    let fits = match money {
        Some(money) => pays(purpose) && money.minor_units() > 0,
        None => !pays(purpose),
    };
    if !fits {
        return Err(Fault::invalid("ceiling"));
    }
    if request.receiver_id.as_ref().is_some_and(|who| !outlet(who)) {
        return Err(Fault::invalid("receiver_id"));
    }
    Ok(Terms {
        purpose,
        currency: money.map(|money| money.currency().code()),
        ceiling: money.map_or(0, Money::minor_units),
        receiver: request
            .receiver_id
            .as_ref()
            .map(|who| who.as_str().to_owned()),
    })
}

/// A code as the person sees it.
struct Shown {
    digits: String,
    scan: String,
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    fn shown(&self, nonce: &[u8], length: u8) -> Shown {
        let hashed = self.secrets.hash("payer-digits-value", &[nonce]);
        let number = hashed
            .first_chunk::<16>()
            .map_or(0, |bytes| u128::from_be_bytes(*bytes));
        let range = 10_u128.saturating_pow(u32::from(length));
        let digits = number.checked_rem(range).unwrap_or(0);
        let width = usize::from(length);
        let scan = self.secrets.hash("payer-scan-value", &[nonce]);
        Shown {
            digits: format!("{digits:0width$}"),
            // 128 bits, as `IDN-083` asks.
            scan: hex(scan.first_chunk::<16>().map_or(&[][..], |half| &half[..])),
        }
    }

    /// The keyed hash of typed digits, bound to their person.
    pub(crate) fn digits_hash(&self, party: PartyId, digits: &str) -> [u8; 32] {
        self.secrets
            .hash("payer-digits", &[&party.to_bytes(), digits.as_bytes()])
    }

    /// The keyed hash of a scanned value.
    pub(crate) fn scan_hash(&self, scan: &str) -> [u8; 32] {
        self.secrets.hash("payer-scan", &[scan.as_bytes()])
    }

    /// No code while the PIN is locked or ended (`IDN-008`); no answer is not a yes.
    pub(crate) async fn pin_allows_codes(&self, party: PartyId) -> Result<bool, Fault> {
        let state = self.outside.pin_state(party).await.ok_or_else(unanswered)?;
        Ok(!matches!(
            state,
            IdentityPinState::Locked | IdentityPinState::Ended
        ))
    }

    /// `identity.CreatePayerCode`: the code of the confirmed purpose, ceiling and receiver. It
    /// ends the one before. The approval makes one code; a repeat shows the same.
    ///
    /// # Errors
    /// `WLT-0001` for terms that no code can have, `WLT-0007` for an approval that made another
    /// code, `WLT-1353` while the PIN is locked, `WLT-1430` while access is not open, and those
    /// of the own session.
    pub async fn create_payer_code(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CreatePayerCode>,
        request: CreatePayerCodeRequest,
    ) -> Result<CreatePayerCodeResponse, Halt<IdentityError>> {
        let approval = admitted.evidence().approval();
        let approval = approval.ok_or(GeneralError::ApprovalRequired)?;
        let asking = Asking::of(admitted.principal()).map_err(|f| Halt::from(f.refusal()))?;
        let content = approval.content().as_str();
        let done = self.make(ctx, &asking, (approval.id(), content), &request);
        done.await.map_err(|fault| fault.halt(asking.session))
    }

    async fn make(
        &self,
        ctx: &mut Context,
        asking: &Asking,
        (approval, content): (ApprovalId, &str),
        request: &CreatePayerCodeRequest,
    ) -> Result<CreatePayerCodeResponse, Fault> {
        let operation = "identity.CreatePayerCode";
        let terms = terms(request)?;
        let own = self.standing(ctx, asking, (Need::Use, operation)).await?;
        self.open_access(ctx, asking.party).await?;
        self.rated_for(ctx, own.device, request).await?;
        if !self.pin_allows_codes(asking.party).await? {
            return Err(IdentityError::PinLocked.into());
        }
        self.known_receiver(request.receiver_id.as_ref()).await?;
        let content = unhex(content).ok_or_else(Fault::damaged)?;
        let mut nonce = [0_u8; 32];
        self.random.fill(&mut nonce);
        let id = row(approval.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "identity.payer",
            "make 1",
            Moment::BeforeChange,
        ));
        let (nonce, expires, length) = ctx
            .transaction_boxed(Cause::operation(operation), |tx| {
                let (terms, content) = (&terms, &content);
                Box::pin(async move {
                    self.store_code(tx, (id, asking.party), terms, (content, nonce))
                        .await
                })
            })
            .await?;
        let shown = self.shown(&nonce, length);
        Ok(CreatePayerCodeResponse {
            approval_id: approval,
            digits: Token::parse(&shown.digits).map_err(|_| Fault::damaged())?,
            scan: Token::parse(&shown.scan).map_err(|_| Fault::damaged())?,
            expires_at: expires,
        })
    }

    /// No code that moves money is made on a phone that the platform rates below the level.
    async fn rated_for(
        &self,
        ctx: &mut Context,
        phone: RowId,
        request: &CreatePayerCodeRequest,
    ) -> Result<(), Fault> {
        use IdentityPayerCodePurpose::{BalancePrint, CardHandout};
        if matches!(request.purpose, BalancePrint | CardHandout) {
            return Ok(());
        }
        let limited = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let devices = [phone];
                    let found = rx.optional::<AnyLimited>((&devices[..],)).await;
                    found.map_err(Fault::from)
                })
            })
            .await?;
        if limited.is_some() {
            return Err(GeneralError::AssuranceTooLow.into());
        }
        Ok(())
    }

    /// A code is bound only to a receiver that exists; no answer is not a yes.
    async fn known_receiver(&self, who: Option<&EntityRef>) -> Result<(), Fault> {
        let Some(who) = who else {
            return Ok(());
        };
        let known = self.outside.receives(who).await.ok_or_else(unanswered)?;
        known
            .then_some(())
            .ok_or(Fault::General(GeneralError::NotFound))
    }

    /// With the access held alone: the code of this approval as it was made, or a new one.
    async fn store_code(
        &self,
        tx: &mut Tx<'_>,
        (id, party): (RowId, PartyId),
        terms: &Terms,
        (content, nonce): (&[u8; 32], [u8; 32]),
    ) -> Result<(Vec<u8>, kit_ids::Instant, u8), Fault> {
        let person = row(party.to_bytes());
        let access = tx.lock::<LockAccessAlone>(&[person]).await?;
        if !matches!(access.first(), Some((state,)) if state == "open") {
            return Err(IdentityError::AccessBlocked.into());
        }
        if let Some(made) = tx.optional::<MadePayerCode>((id,)).await? {
            let (of, purpose, currency, ceiling, receiver, nonce, length, At(until)) = made;
            let same = of == person
                && purpose == terms.purpose.code()
                && currency.as_deref() == terms.currency
                && ceiling == terms.ceiling
                && receiver == terms.receiver;
            if !same {
                return Err(GeneralError::KeyReused.into());
            }
            let length = u8::try_from(length).map_err(|_| Fault::damaged())?;
            return Ok((nonce, until, length));
        }
        let length = self.settings.payer_code_digits;
        let shown = self.shown(&nonce, length);
        let digits = self.digits_hash(party, &shown.digits);
        let scan = self.scan_hash(&shown.scan);
        let seconds = i32::try_from(self.settings.payer_code_seconds).unwrap_or(0);
        tx.run::<EndPayerCodes>((person,)).await?;
        let values = (
            id,
            person,
            terms.purpose.code(),
            terms.currency,
            terms.ceiling,
            terms.receiver.as_deref(),
            &content[..],
            &nonce[..],
            i16::from(length),
            &digits[..],
            &scan[..],
            i16::from(self.settings.payer_code_tries),
            seconds,
        );
        let At(until) = tx
            .optional::<AddPayerCode>(values)
            .await?
            .ok_or_else(Fault::damaged)?
            .0;
        tx.run::<AddSignal>(("payer_code_made", person, None, None, None))
            .await?;
        tell(tx).await?;
        Ok((nonce.to_vec(), until, length))
    }

    /// `identity.CancelPayerCode`. A repeat changes nothing; also from a locked screen.
    ///
    /// # Errors
    /// `WLT-0004` for a code that is not the person's own, `WLT-1400` for one that was used,
    /// and those of the own session.
    pub async fn cancel_payer_code(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CancelPayerCode>,
        request: CancelPayerCodeRequest,
    ) -> Result<CancelPayerCodeResponse, Halt<IdentityError>> {
        let asking = Asking::of(admitted.principal()).map_err(|f| Halt::from(f.refusal()))?;
        let done = self.cancel(ctx, &asking, request.approval_id).await;
        done.map_err(|fault| fault.halt(asking.session))?;
        Ok(CancelPayerCodeResponse {
            approval_id: request.approval_id,
        })
    }

    async fn cancel(
        &self,
        ctx: &mut Context,
        asking: &Asking,
        approval: ApprovalId,
    ) -> Result<(), Fault> {
        let operation = "identity.CancelPayerCode";
        self.standing(ctx, asking, (Need::Unlocked, operation))
            .await?;
        let (person, id) = (row(asking.party.to_bytes()), row(approval.to_bytes()));
        self.boundaries.step_boundary(Boundary::new(
            "identity.payer",
            "cancel 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(operation), |tx| {
            Box::pin(async move {
                tx.lock::<LockAccess>(&[person]).await?;
                let found = tx.lock::<LockPayerCode>(&[id]).await?;
                let found = found.first().filter(|found| found.0 == person);
                let Some(found) = found else {
                    return Err(GeneralError::NotFound.into());
                };
                match found.7.as_str() {
                    "redeemed" => Err(IdentityError::PayerCodeInvalid.into()),
                    "active" => {
                        tx.run::<EndPayerCodes>((person,)).await?;
                        Ok::<_, Fault>(())
                    }
                    _ => Ok(()),
                }
            })
        })
        .await
    }
}

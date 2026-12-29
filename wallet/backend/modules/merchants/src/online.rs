// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Online shops: keys, notices, and the payments that their servers ask for (MER-090 to MER-099).

use kit_contract::{Admitted, Declared, Hash, Wire};
use kit_db::{At, Context};
use kit_errors::GeneralError;
use kit_ids::Instant;
use serde_json::{Value, json};

use crate::core::{Work, parse, read, read_id, text};
use crate::fault::{DAMAGED, Fault};
use crate::once::Once;
use crate::queries::Checkout;
use crate::selling::after;
use crate::{
    CancelOnlinePaymentRequest, CancelOnlinePaymentResponse, CreateKeyRequest, CreateKeyResponse,
    CreateOnlinePaymentRequest, CreateOnlinePaymentResponse, GetOnlinePaymentRequest,
    GetOnlinePaymentResponse, MerchantError, MerchantModule, OpenCheckoutRequest,
    OpenCheckoutResponse, Outside, PutWebhookRequest, PutWebhookResponse,
    RefundOnlinePaymentRequest, RefundOnlinePaymentResponse, RepeatNoticesRequest,
    RepeatNoticesResponse, RevokeKeyRequest, RevokeKeyResponse, codes, op,
};

/// Seconds between the clock of a shop and this one (MER-091).
const WINDOW: u32 = 300;

/// A call that a server of a shop has signed.
#[derive(Clone, Debug)]
pub struct ShopCall {
    /// Which key.
    pub fingerprint: Hash,
    /// When it was signed.
    pub signed_at: Instant,
    /// A value that is used once.
    pub nonce: String,
    /// Method and web address.
    pub target: String,
    /// The network address of the server.
    pub address: String,
    /// Hash of the body.
    pub body: Hash,
    /// The signature over [`ShopCall::signed_text`].
    pub signature: Vec<u8>,
}

impl ShopCall {
    /// The text that the shop signs. A line break in no part of it can move a border.
    #[must_use]
    pub fn signed_text(&self) -> String {
        format!(
            "{}\n{}\n{}\n{}\n{}",
            self.fingerprint.as_str(),
            self.signed_at,
            self.nonce,
            self.target,
            self.body.as_str()
        )
    }

    fn well_formed(&self) -> bool {
        let good = |text: &str, most: usize| {
            !text.is_empty()
                && text.len() <= most
                && text.bytes().all(|b| (b' '..=b'~').contains(&b))
        };
        good(&self.nonce, 64) && good(&self.target, 600) && good(&self.address, 64)
    }
}

/// The shop behind a call that was accepted. The edge acts for `shop` with the right
/// `key:<key>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShopCaller {
    /// The `sto_` ID.
    pub shop: String,
    /// The key.
    pub key: String,
    /// Whether it is the test shop, which never moves money.
    pub test: bool,
}

/// What the owner approves covers later refunds of the key too, so its limits are never open.
fn seconds(asked: u32, most: u32) -> Result<u32, Fault> {
    if (60..=most).contains(&asked) {
        return Ok(asked);
    }
    Err(GeneralError::InvalidRequest { field: "expiresIn" }.into())
}

impl<O: Outside> MerchantModule<O> {
    /// Checks a signed call and takes it, once. Every refusal has the one code `WLT-2114`, so that
    /// nobody learns which part was wrong (MER-091).
    ///
    /// # Errors
    /// `WLT-2114`, `WLT-0009` above the limit of the key, or no answer of a part that is needed.
    pub async fn shop_call(
        &self,
        ctx: &mut Context,
        call: &ShopCall,
    ) -> Result<ShopCaller, kit_contract::Refusal<MerchantError>> {
        self.taken(ctx, call).await.map_err(Into::into)
    }

    async fn taken(&self, ctx: &mut Context, call: &ShopCall) -> Result<ShopCaller, Fault> {
        let refused = || Fault::from(MerchantError::PartnerRequestRefused);
        if !call.well_formed() {
            return Err(refused());
        }
        let print = call.fingerprint.as_str();
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move {
                    Ok::<_, Fault>(tx.optional::<crate::queries::PublicKey>((print,)).await?)
                })
            })
            .await?;
        let (public_key,) = found.ok_or_else(refused)?;
        let text = call.signed_text();
        if !self
            .outside
            .verifies(&public_key, &text, &call.signature)
            .await?
        {
            return Err(refused());
        }
        let work = Work {
            name: "take_call",
            who: &self.itself(),
            request: &json!({
                "fingerprint": print, "signedAt": call.signed_at.to_string(),
                "nonce": call.nonce, "address": call.address,
            }),
            given: &json!({"window": WINDOW}),
        };
        let taken = self
            .note(ctx, "merchants.TakeCall", work)
            .await?
            .ok_or(DAMAGED)?;
        Ok(ShopCaller {
            shop: crate::core::text(&taken, "shopId")?.to_owned(),
            key: crate::core::text(&taken, "key")?.to_owned(),
            test: crate::core::text(&taken, "environment")? != "live",
        })
    }

    /// One change of an online shop, once for each key of the request and each key of the shop.
    async fn shop_change<D, A>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<D>,
        request: &D::Request,
        change: &'static str,
        given: Value,
    ) -> Result<A, Fault>
    where
        D: Declared,
        A: Wire + Send + Sync,
    {
        let who = self.shop_of(ctx, admitted).await?;
        let once = Once::named(admitted, request, text(&who, "key")?)?;
        if let Some(first) = once.known(ctx).await? {
            return Ok(first);
        }
        self.commit::<D, A>(ctx, &once, change, (&who, &request.write(), given))
            .await
    }

    pub(crate) async fn new_online(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CreateOnlinePayment>,
        request: CreateOnlinePaymentRequest,
    ) -> Result<CreateOnlinePaymentResponse, Fault> {
        let values = self.values().await?;
        let lasts = seconds(request.expires_in, values.link_seconds)?;
        let given = json!({
            "expiresAt": after(self.clock.now(), lasts)?.to_string(), "zone": values.zone,
            "receipt": self.receipt(), "web": codes::front(&values, &*self.clock, &*self.random),
        });
        self.shop_change(ctx, admitted, &request, "create_online", given)
            .await
    }

    pub(crate) async fn online(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetOnlinePayment>,
        request: GetOnlinePaymentRequest,
    ) -> Result<GetOnlinePaymentResponse, Fault> {
        let who = self.shop_of(ctx, admitted).await?;
        let asked = (&who, &request.write(), &Value::Null);
        read(self.read_as(ctx, "get_online", asked).await?)
    }

    pub(crate) async fn end_online(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CancelOnlinePayment>,
        request: CancelOnlinePaymentRequest,
    ) -> Result<CancelOnlinePaymentResponse, Fault> {
        self.shop_change(ctx, admitted, &request, "cancel_online", Value::Null)
            .await
    }

    /// Under the authority that the owner gave with the key, within its limits (MER-096). The
    /// reference of the shop names it: the same reference under a new key asks what became of it.
    pub(crate) async fn refund_order(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RefundOnlinePayment>,
        request: RefundOnlinePaymentRequest,
    ) -> Result<RefundOnlinePaymentResponse, Fault> {
        let who = self.shop_of(ctx, admitted).await?;
        let once = Once::named(admitted, &request, text(&who, "key")?)?;
        if let Some(first) = once.known(ctx).await? {
            return Ok(first);
        }
        let shop = text(&who, "shop")?.to_owned();
        let facts = self.facts(ctx, &shop).await?;
        let values = self.values().await?;
        let funds = self.funds(text(&facts, "merchantId")?, &facts).await?;
        let movement = kit_ids::MovementId::new(&*self.clock, &*self.random).to_string();
        let given = json!({
            "periodSeconds": values.refund_seconds, "zone": values.zone,
            "ids": {"movement": movement}, "unsettled": funds.unsettled, "wallet": funds.wallet,
        });
        let wire = request.write();
        let work = Work {
            name: "refund_online",
            who: &who,
            request: &wire,
            given: &given,
        };
        let first = self
            .note(ctx, "merchants.RefundOnline", work)
            .await?
            .ok_or(DAMAGED)?;
        let sent = self.send_refund(ctx, text(&first, "refundId")?).await;
        // Without an answer the refund is open, and that is what the shop is told.
        if !matches!(
            sent,
            Ok(()) | Err(Fault::General(GeneralError::DependencyUnavailable { .. }))
        ) {
            return Err(sent.err().unwrap_or(DAMAGED));
        }
        let mut last = self
            .note(ctx, "merchants.RefundOnline", work)
            .await?
            .ok_or(DAMAGED)?;
        if let Some(last) = last.as_object_mut() {
            last.remove("refundId");
        }
        self.keep(ctx, &once, "merchants.KeepRefund", read(last)?)
            .await
    }

    /// The page of a link: no person signs in for it, and an address that nobody has given is like
    /// one that has ended.
    pub(crate) async fn checkout(
        &self,
        ctx: &mut Context,
        _admitted: &Admitted<op::OpenCheckout>,
        request: OpenCheckoutRequest,
    ) -> Result<OpenCheckoutResponse, Fault> {
        let missing = || Fault::from(MerchantError::CodeNotPayable);
        let link: kit_ids::PaymentLinkId =
            read_id(request.address.as_str()).map_err(|_| missing())?;
        let (link, at) = (link.to_string(), At(self.clock.now()));
        let link = &*link;
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<Checkout>((link, at)).await?) })
            })
            .await?;
        let mut page = parse(&found.and_then(|(page,)| page).ok_or_else(missing)?)?;
        let state = text(&page, "state")?;
        let live = text(&page, "environment")? == "MERCHANT_ENVIRONMENT_LIVE";
        let content = if state == "MERCHANT_CODE_STATE_OPEN" && live {
            let about = json!({
                "name": page.get("publicName"), "category": page.get("category"),
                "currency": page.get("currency"),
            });
            let code = match page.get("amount") {
                Some(amount) => json!({"id": link, "amount": amount}),
                None => json!({"id": link}),
            };
            Some(codes::content(&self.values().await?, &about, &code)?)
        } else {
            None
        };
        let fields = page.as_object_mut().ok_or(DAMAGED)?;
        for inner in ["linkId", "category", "currency"] {
            fields.remove(inner);
        }
        if let Some(content) = content {
            fields.insert("content".to_owned(), Value::String(content));
        }
        read(json!({"checkout": page}))
    }

    pub(crate) async fn new_key(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CreateKey>,
        request: CreateKeyRequest,
    ) -> Result<CreateKeyResponse, Fault> {
        let given = json!({"overlapSeconds": self.values().await?.key_overlap_seconds});
        self.change(ctx, admitted, &request, "create_key", given)
            .await
    }

    pub(crate) async fn end_key(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RevokeKey>,
        request: RevokeKeyRequest,
    ) -> Result<RevokeKeyResponse, Fault> {
        self.change(ctx, admitted, &request, "revoke_key", Value::Null)
            .await
    }

    pub(crate) async fn set_webhook(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PutWebhook>,
        request: PutWebhookRequest,
    ) -> Result<PutWebhookResponse, Fault> {
        self.change(ctx, admitted, &request, "put_webhook", Value::Null)
            .await
    }

    pub(crate) async fn send_again(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RepeatNotices>,
        request: RepeatNoticesRequest,
    ) -> Result<RepeatNoticesResponse, Fault> {
        let given = json!({"keptSeconds": self.values().await?.notice_seconds});
        self.change(ctx, admitted, &request, "repeat_notices", given)
            .await
    }
}

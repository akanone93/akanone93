// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Calls the module by the names of its operations, as the request layer does.

use kit_contract::{Body, Call, Caller, Door, Halted, Operation, Refusal, enter, leave};
use kit_errors::GeneralError;
use merchants::{MerchantApi, MerchantError, OPERATIONS, op};

use crate::world::World;

macro_rules! door {
    ($world:ident, $call:ident, $name:ident, $request:ident; $($op:ident $method:ident,)+) => {
        match $name {
            $(stringify!($op) => {
                let (admitted, request) = enter::<op::$op>($call, $request)?;
                let mut context = $world.context();
                let done = $world.module.$method(&mut context, &admitted, request).await;
                Ok(leave(&done?))
            })+
            _ => Err(Refusal::<MerchantError>::from(GeneralError::NotFound).into()),
        }
    };
}

impl Door for World {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, name: &str, request: Body) -> Result<Body, Halted> {
        // The edge has taken the signature of the shop and says which shop and key it was.
        let online = name.contains("OnlinePayment") && call.principal().caller() == Caller::Partner;
        let shop = online.then(|| Self::for_shop(call));
        let call = shop.as_ref().unwrap_or(call);
        door! { self, call, name, request;
            Apply apply,
            Upgrade upgrade,
            GetMerchant get_merchant,
            GetOwnMerchant get_own_merchant,
            ListMerchants list_merchants,
            AcceptContract accept_contract,
            DecideApplication decide_application,
            ApproveContract approve_contract,
            ApproveName approve_name,
            AddShop add_shop,
            AddTill add_till,
            UpdateShop update_shop,
            UpdateTill update_till,
            AddCashier add_cashier,
            UpdateAccess update_access,
            RemoveAccess remove_access,
            ChangeName change_name,
            ChangeCategory change_category,
            OpenShift open_shift,
            CloseShift close_shift,
            CreateDynamicCode create_dynamic_code,
            CreateLink create_link,
            CancelLink cancel_link,
            ReplaceCode replace_code,
            ListLinks list_links,
            GetPoster get_poster,
            RequestByCustomerCode request_by_customer_code,
            ResolveCode resolve_code,
            StartCardPayment start_card_payment,
            ListPayments list_payments,
            GetPayment get_payment,
            CheckReceipt check_receipt,
            GetPaper get_paper,
            PrepareRefund prepare_refund,
            GetSettlement get_settlement,
            GetPriceList get_price_list,
            PutPriceList put_price_list,
            GetReport get_report,
            ListDisputes list_disputes,
            SubmitEvidence submit_evidence,
            AcceptDispute accept_dispute,
            CreateKey create_key,
            PutWebhook put_webhook,
            RevokeKey revoke_key,
            RepeatNotices repeat_notices,
            ListKeys list_keys,
            ListWebhooks list_webhooks,
            OpenCheckout open_checkout,
            CreateOnlinePayment create_online_payment,
            GetOnlinePayment get_online_payment,
            CancelOnlinePayment cancel_online_payment,
            RefundOnlinePayment refund_online_payment,
            SetStatus set_status,
            Close close,
            EndPayoutAccount end_payout_account,
        }
    }
}

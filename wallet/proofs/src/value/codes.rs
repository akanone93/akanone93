// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Codes that stand as a value in a confirmation. A code outside of these lists is refused.

use alloc::borrow::ToOwned as _;
use alloc::string::String;

use crate::words::Word;

codes! {
    /// How the name of the receiving side fits what the person typed.
    pub enum NameCheck {
        /// It is the same.
        Confirmed = "confirmed",
        /// It is another one.
        Differs = "differs",
        /// Nobody has compared it.
        NotChecked = "not_checked",
    }
}

codes! {
    /// What a payer code is good for.
    pub enum CodePurpose {
        /// Cash at an agent.
        CashOut = "cash_out",
        /// A payment in a shop.
        MerchantPayment = "merchant_payment",
        /// A printed balance.
        BalancePrint = "balance_print",
        /// The handing over of a card.
        CardHandout = "card_handout",
    }
}

/// ISO 3166-1 alpha-2, in the small letters of a code.
const COUNTRIES: &str = "\
    ad ae af ag ai al am ao aq ar as at au aw ax az ba bb bd be bf bg bh bi bj bl bm bn bo bq br \
    bs bt bv bw by bz ca cc cd cf cg ch ci ck cl cm cn co cr cu cv cw cx cy cz de dj dk dm do dz \
    ec ee eg eh er es et fi fj fk fm fo fr ga gb gd ge gf gg gh gi gl gm gn gp gq gr gs gt gu gw \
    gy hk hm hn hr ht hu id ie il im in io iq ir is it je jm jo jp ke kg kh ki km kn kp kr kw ky \
    kz la lb lc li lk lr ls lt lu lv ly ma mc md me mf mg mh mk ml mm mn mo mp mq mr ms mt mu mv \
    mw mx my mz na nc ne nf ng ni nl no np nr nu nz om pa pe pf pg ph pk pl pm pn pr ps pt pw py \
    qa re ro rs ru rw sa sb sc sd se sg sh si sj sk sl sm sn so sr ss st sv sx sy sz tc td tf tg \
    th tj tk tl tm tn to tr tt tv tw tz ua ug um us uy uz va vc ve vg vi vn vu wf ws ye yt za zm \
    zw";

/// A country by its code of ISO 3166-1, written in small letters. Another code is refused.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Country(String);

impl Word for Country {
    fn guess(text: &str) -> Option<Self> {
        COUNTRIES
            .split(' ')
            .any(|known| known == text)
            .then(|| Self(text.to_owned()))
    }

    fn write(&self) -> String {
        self.0.clone()
    }
}

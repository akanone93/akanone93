// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `payment.PrepareMerchant` (PMT-060 to PMT-066). What a code means is only what
//! `merchant.ResolveCode` answers; the text inside a code is never shown and no address in it
//! is ever opened.

use kit_contract::{Admitted, PersonalText, UuidText, Wire};
use kit_db::{Cause, Context, Digest};
use kit_flow::{Boundary, Moment};
use kit_money::Money;
use serde_json::json;

use crate::check::stored;
use crate::fault::{Fault, invalid};
use crate::module::{PaymentModule, Reading, customer};
use crate::once::Once;
use crate::ports::{Outside, QuoteAsk, Resolved, Rules, Shop};
use crate::queries::{InsertShop, MarkUssd, ShopHeld};
use crate::records::{row, uuid};
use crate::{
    PaymentError, PaymentKind, PaymentQuote, PaymentShopWarning, PrepareMerchantRequest,
    PrepareMerchantResponse, op,
};

const NAME: &str = "payment.PrepareMerchant";
/// The longest text that is taken as a code.
const LONGEST: usize = 512;

/// Refuses a code with a web address or a scheme of its own, before anyone reads it.
fn supported(code: &str) -> Result<(), Fault> {
    if code.is_empty() || code.len() > LONGEST || code.chars().any(char::is_control) {
        return Err(PaymentError::CodeNotSupported.into());
    }
    let lower = code.to_ascii_lowercase();
    let scheme = lower.split_once(':').is_some_and(|(head, _)| {
        head.starts_with(|c: char| c.is_ascii_alphabetic())
            && head
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+.-".contains(&b))
    });
    let address = ["://", "http:", "https:", "www."]
        .iter()
        .any(|part| lower.contains(part));
    if scheme || address {
        return Err(PaymentError::CodeNotSupported.into());
    }
    Ok(())
}

/// Whether a name can be shown: no invisible or directing character, no look-alike forms of
/// Latin letters, and no Latin mixed with the letters that look like it.
pub(crate) fn honest(name: &str) -> bool {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{180e}'
                | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202f}'
                | '\u{2060}'..='\u{206f}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}'
                | '\u{ff00}'..='\u{ffef}' | '\u{1d400}'..='\u{1d7ff}'
                | '\u{e0000}'..='\u{e01ef}')
    };
    let latin = |c: char| c.is_ascii_alphabetic() || matches!(c, '\u{c0}'..='\u{24f}');
    let alike = |c: char| {
        matches!(c, '\u{370}'..='\u{3ff}' | '\u{400}'..='\u{52f}' | '\u{530}'..='\u{58f}'
            | '\u{13a0}'..='\u{13ff}')
    };
    !name.trim().is_empty()
        && name.trim() == name
        && name.chars().count() <= 100
        && !name.chars().any(hidden)
        && !(name.chars().any(latin) && name.chars().any(alike))
}

/// Two names without case, spaces and punctuation.
fn same_name(one: &str, other: &str) -> bool {
    let plain = |name: &str| -> String {
        name.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    plain(one) == plain(other)
}

/// Whether the answer of `merchants` has its form.
fn well_formed(shop: &Shop) -> bool {
    let id = |text: &str, prefixes: &[&str]| {
        prefixes.iter().any(|p| {
            text.strip_prefix(p).is_some_and(|rest| {
                rest.len() == 26 && rest.bytes().all(|b| b.is_ascii_alphanumeric())
            })
        })
    };
    id(&shop.merchant_id, &["mer_"])
        && id(&shop.place.shop_id, &["sto_"])
        && shop
            .place
            .till_id
            .as_deref()
            .is_none_or(|t| id(t, &["til_"]))
        && id(&shop.place.code_id, &["qrc_", "lnk_", "til_"])
        && kit_contract::Code::parse(&shop.category).is_ok()
        && shop
            .fixed
            .is_none_or(|f| f.currency() == shop.currency && f.minor_units() > 0)
}

/// The price and the tip that are paid.
struct Sum {
    total: Money,
    tip: Option<Money>,
}

/// The price of the code or of the customer, and the tip within its rule (PMT-065, PMT-066).
fn sum(rules: &Rules, shop: &Shop, request: &PrepareMerchantRequest) -> Result<Sum, Fault> {
    let price = request.amount.or(shop.fixed).ok_or(invalid("amount"))?;
    let fits = price.currency() == shop.currency
        && price.minor_units() > 0
        && shop.fixed.is_none_or(|fixed| fixed == price);
    if !fits {
        return Err(PaymentError::AmountNotAllowed {
            minimum: shop.fixed,
            maximum: shop.fixed,
        }
        .into());
    }
    let tip = request.tip.filter(|tip| tip.minor_units() != 0);
    let Some(tip) = tip else {
        return Ok(Sum { total: price, tip });
    };
    let most = i128::from(price.minor_units()).saturating_mul(rules.tip_max_percent.into());
    let asked = i128::from(tip.minor_units()).saturating_mul(100);
    if !shop.tips || tip.currency() != shop.currency || tip.minor_units() < 0 || asked > most {
        return Err(PaymentError::TipNotAllowed.into());
    }
    let total = price.minor_units().checked_add(tip.minor_units());
    let total = total.ok_or(PaymentError::TipNotAllowed)?;
    Ok(Sum {
        total: Money::new(shop.currency, total),
        tip: Some(tip),
    })
}

/// What the review warns of (PMT-062).
fn warnings(rules: &Rules, shop: &Shop, entered: Option<&str>) -> Vec<PaymentShopWarning> {
    let differs = |name: Option<&str>| name.is_some_and(|n| !same_name(n, &shop.name));
    [
        (
            shop.age_days < rules.new_merchant_age_days,
            PaymentShopWarning::NewMerchant,
        ),
        (!shop.verified, PaymentShopWarning::Unverified),
        (
            differs(shop.name_in_code.as_deref()),
            PaymentShopWarning::CodeNameDiffers,
        ),
        (differs(entered), PaymentShopWarning::EnteredNameDiffers),
    ]
    .into_iter()
    .filter_map(|(warns, warning)| warns.then_some(warning))
    .collect()
}

fn text(value: Option<&PersonalText>) -> Option<&str> {
    value.map(|v| v.reveal_for(&Reading).as_str())
}

/// The purchase of one shop payment.
struct Held<'a> {
    party: &'a str,
    shop: &'a Shop,
    sum: &'a Sum,
    note: Option<String>,
    key: Digest,
}

/// The answer of a preparation: the quote and what the payer is shown of the shop.
fn answered(
    quote: &(UuidText, PaymentQuote),
    shop: &Shop,
    sum: &Sum,
    warned: &[PaymentShopWarning],
) -> Result<PrepareMerchantResponse, Fault> {
    let mut value = json!({
        "purchaseId": quote.0.as_str(), "quote": quote.1.write(),
        "merchantName": shop.name, "category": shop.category, "verified": shop.verified,
        "warnings": warned.iter().map(Wire::write).collect::<Vec<_>>(),
    });
    if let Some(object) = value.as_object_mut() {
        let branch = shop.shop_name.as_ref().map(|b| ("shopName", json!(b)));
        let tip = sum.tip.map(|t| ("tip", t.write()));
        for (name, part) in branch.into_iter().chain(tip) {
            object.insert(name.to_owned(), part);
        }
    }
    PrepareMerchantResponse::accept(value).map_err(|_| Fault::Damaged("answer"))
}

impl<O: Outside> PaymentModule<O> {
    /// What the code leads to; only a shop that may be paid comes back.
    async fn resolve(&self, code: &str) -> Result<Box<Shop>, Fault> {
        let rules = self.rules();
        let call = self.outside.resolve_code(code);
        let found = tokio::time::timeout(rules.lookup_timeout, call).await;
        let found = found.map_err(|_| crate::ports::Down)??;
        let shop = match found {
            Resolved::Shop(shop) => shop,
            Resolved::Person => return Err(PaymentError::PersonalCode.into()),
            Resolved::NotPayable => return Err(PaymentError::CodeNotPayable.into()),
            Resolved::NotSupported => return Err(PaymentError::CodeNotSupported.into()),
        };
        let names = [Some(shop.name.as_str()), shop.shop_name.as_deref()];
        if !well_formed(&shop) || !names.into_iter().flatten().all(honest) {
            self.outside.alert("merchant_answer_refused").await;
            return Err(PaymentError::CodeNotPayable.into());
        }
        Ok(shop)
    }

    pub(crate) async fn prepare_the_shop(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareMerchant>,
        request: PrepareMerchantRequest,
    ) -> Result<PrepareMerchantResponse, Fault> {
        let party = customer(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        let first = self.begin(ctx, &once, NAME).await?;
        let scanned = request.code.reveal_for(&Reading).as_str();
        supported(scanned)?;
        if first.is_none() {
            let key = once.derive(&self.keys, "check");
            self.count_check(ctx, &party, key).await?;
        }
        let shop = self.resolve(scanned).await?;
        if !request.name_confirmed {
            return Err(PaymentError::ConfirmationNeeded.into());
        }
        let rules = self.rules();
        let sum = sum(&rules, &shop, &request)?;
        if self.own_source(&party, &request.source).await? != shop.currency {
            return Err(invalid("source"));
        }
        let note = match text(request.note.as_ref()) {
            Some(note) => {
                let key = once.derive(&self.keys, "note");
                Some(self.outside.put_note(&party, note, key).await?)
            }
            None => None,
        };
        let purchase = uuid(once.derive(&self.keys, "purchase"))?;
        // A single-use code has one key for all who pay it; any other use has its own.
        let resolved_code = shop.place.code_id.as_bytes();
        let hashed: [&[u8]; 2] = if shop.single_use {
            [resolved_code, b"once"]
        } else {
            [resolved_code, purchase.as_str().as_bytes()]
        };
        let held = Held {
            party: &party,
            shop: &shop,
            sum: &sum,
            note,
            key: Digest::new(self.keys.hash("code", &hashed)),
        };
        let quote = match first {
            Some(first) => {
                self.shop_again(ctx, admitted, &once, &held, &first, &request)
                    .await?
            }
            None => {
                self.hold_shop(ctx, admitted, &once, &held, &purchase, &request)
                    .await?
            }
        };
        let entered = text(request.entered_name.as_ref());
        answered(&quote, &shop, &sum, &warnings(&rules, &shop, entered))
    }

    fn shop_ask(held: &Held<'_>, request: &PrepareMerchantRequest, purchase: &str) -> QuoteAsk {
        QuoteAsk {
            movement_type: crate::pay::movement_of(PaymentKind::Merchant).0,
            source: request.source.clone(),
            biller_id: held.shop.merchant_id.clone(),
            target_ref: held.shop.place.code_id.clone(),
            purchase_id: purchase.to_owned(),
            amount: held.sum.total,
            tip: held.sum.tip,
            shop: Some(held.shop.place.clone()),
            counter: None,
        }
    }

    /// The same request again: the same quote, if the code still leads where it did.
    async fn shop_again(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareMerchant>,
        once: &Once,
        held: &Held<'_>,
        first: &str,
        request: &PrepareMerchantRequest,
    ) -> Result<(UuidText, PaymentQuote), Fault> {
        let (id, party) = (row(first)?, held.party);
        let stored_row = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<ShopHeld>((id, party)).await?) })
            })
            .await?;
        let (merchant, code, amount, _) = stored_row.ok_or(Fault::Damaged("purchase"))?;
        let same = merchant.as_deref() == Some(held.shop.merchant_id.as_str())
            && code.as_deref() == Some(held.shop.place.code_id.as_str())
            && stored(held.shop.currency.code(), amount)? == held.sum.total;
        if !same {
            return Err(PaymentError::CodeNotPayable.into());
        }
        let ask = Self::shop_ask(held, request, first);
        let quote = self.quote_of(admitted, once, &ask).await?;
        let purchase = UuidText::parse(first).map_err(|_| Fault::Damaged("purchase"))?;
        Ok((purchase, quote))
    }

    async fn hold_shop(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareMerchant>,
        once: &Once,
        held: &Held<'_>,
        purchase: &UuidText,
        request: &PrepareMerchantRequest,
    ) -> Result<(UuidText, PaymentQuote), Fault> {
        let plan = held.plan();
        // A twin of this request may hold the code by now: then it is ours, not another's.
        if let Err(fault) = self.free(ctx, &plan).await
            && self.begin(ctx, once, NAME).await?.is_none()
        {
            return Err(taken(fault));
        }
        let ask = Self::shop_ask(held, request, purchase.as_str());
        let quote = self.quote_of(admitted, once, &ask).await?;
        let (id, quoted, plan) = (purchase.as_str(), &quote, &plan);
        let ussd = crate::pay::over_ussd(admitted);
        self.boundaries
            .step_boundary(Boundary::new(NAME, "hold_shop", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(NAME), |tx| {
            Box::pin(async move {
                if once.claim(tx).await?.is_some() {
                    return Ok(());
                }
                crate::pay::judge(tx, plan).await.map_err(taken)?;
                let quote_id = quoted.quote_id.to_string();
                let expires = quoted.expires_at.to_string();
                let shop = held.shop;
                let params = (
                    row(id)?,
                    held.party,
                    shop.merchant_id.as_str(),
                    shop.place.shop_id.as_str(),
                    shop.place.till_id.as_deref(),
                    shop.place.code_id.as_str(),
                    shop.single_use,
                    held.key,
                    held.sum.total.minor_units(),
                    shop.currency.code(),
                    held.sum.tip.map_or(0, Money::minor_units),
                    held.note.as_deref(),
                    quote_id.as_str(),
                    expires.as_str(),
                );
                tx.run::<InsertShop>(params).await?;
                if ussd {
                    tx.run::<MarkUssd>((row(id)?,)).await?;
                }
                once.keep(tx, id).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok((purchase.clone(), quote))
    }
}

/// For a code, a bill that is in payment or paid is a code that cannot be paid.
fn taken(fault: Fault) -> Fault {
    match fault {
        Fault::Own(PaymentError::AlreadyBeingPaid | PaymentError::NothingToPay) => {
            PaymentError::CodeNotPayable.into()
        }
        other => other,
    }
}

impl Held<'_> {
    /// The guard of one payment per bill, for a code.
    fn plan(&self) -> crate::pay::Plan {
        crate::pay::Plan {
            party: self.party.to_owned(),
            kind: PaymentKind::Merchant,
            biller: self.shop.merchant_id.clone(),
            product: None,
            lookup: None,
            target_ref: String::new(),
            target_hash: self.key,
            target_masked: String::new(),
            bill_key: self.key,
            numbered: self.shop.single_use,
            partial: false,
            amount: self.sum.total,
            seat: None,
            asked_by: None,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test may stop at a broken answer")]

    use std::time::Duration;

    use kit_contract::Wire;
    use kit_money::{Currency, Money};
    use serde_json::{Value, json};

    use super::{sum, supported, warnings};
    use crate::ports::{Rules, Shop, ShopRef};
    use crate::{PaymentShopWarning, PrepareMerchantRequest};

    fn money(units: i64) -> Money {
        Money::new(Currency::parse("ETB").unwrap(), units)
    }

    const fn seconds(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn rules() -> Rules {
        Rules {
            catalogue_refresh: seconds(86_400),
            debits_allowed: true,
            debits_without_confirmation: false,
            debit_refund_days: 56,
            debit_unauthorised_months: 13,
            debit_max: 100_000,
            debit_notice_days: 1,
            catalogue_max_removal: 10,
            lookup_timeout: seconds(2),
            lookups_per_hour: 30,
            bill_lifetime: seconds(900),
            failure_share: 20,
            minimum_sample: 20,
            biller_window: seconds(3_600),
            token_retries: vec![seconds(5), seconds(30), seconds(120), seconds(600)],
            token_then: seconds(1_800),
            token_alert_age: seconds(1_800),
            token_retention: seconds(730 * 86_400),
            resends_per_day: 5,
            reminder_lead_days: 3,
            favourites_max: 20,
            new_merchant_age_days: 30,
            tip_max_percent: 30,
            programs_max: 0,
            program_answer_time: Duration::from_mins(15),
            auto_pay_notice_days: 2,
            auto_pay_minute: 360,
            auto_pay_retry_minutes: vec![720, 1_080],
            auto_pay_pause_after: 3,
            minute_of_day: 600,
            saved_list_max: 500,
            favourite_list_max: 100,
            token_missing_retry: seconds(86_400),
            today: "2026-12-01".to_owned(),
            languages: vec!["en".to_owned()],
        }
    }

    fn shop(fixed: Option<i64>) -> Shop {
        Shop {
            merchant_id: "mer_01m8qedc00e008000000000001".to_owned(),
            place: ShopRef {
                shop_id: "sto_01m8qedc00e008000000000001".to_owned(),
                till_id: None,
                code_id: "qrc_01m8qedc00e008000000000001".to_owned(),
            },
            name: "Alpha Bakery".to_owned(),
            name_in_code: None,
            category: "food".to_owned(),
            shop_name: None,
            verified: true,
            age_days: 30,
            currency: Currency::parse("ETB").unwrap(),
            fixed: fixed.map(money),
            single_use: false,
            tips: true,
        }
    }

    fn asked(amount: Option<i64>, tip: Option<i64>) -> PrepareMerchantRequest {
        let mut value = json!({"code": "a", "nameConfirmed": true,
            "source": {"walletId": "wal_01m8qedc00e008000000000001"}});
        let mut put = |key: &str, units: Option<i64>| {
            if let (Some(units), Value::Object(all)) = (units, &mut value) {
                all.insert(key.to_owned(), money(units).write());
            }
        };
        put("amount", amount);
        put("tip", tip);
        PrepareMerchantRequest::accept(value).unwrap()
    }

    // Verifies: PMT-065, PMT-066.
    #[test]
    fn a_fixed_price_stays_and_a_tip_is_asked_for_and_bounded() {
        let rules = rules();
        let total = |shop: &Shop, amount, tip| {
            let done = sum(&rules, shop, &asked(amount, tip)).ok()?;
            Some((done.total.minor_units(), done.tip.map(Money::minor_units)))
        };
        let (fixed, open) = (shop(Some(1_000)), shop(None));
        assert_eq!(total(&fixed, None, None), Some((1_000, None)));
        assert_eq!(total(&fixed, Some(1_000), None), Some((1_000, None)));
        assert_eq!(total(&fixed, Some(999), None), None);
        assert_eq!(total(&open, None, None), None);
        // Thirty in a hundred at most, shown apart from the price.
        assert_eq!(
            total(&open, Some(1_000), Some(300)),
            Some((1_300, Some(300)))
        );
        assert_eq!(total(&open, Some(1_000), Some(301)), None);
        assert_eq!(total(&open, Some(i64::MAX), Some(1)), None);
        let no_tips = Shop {
            tips: false,
            ..open
        };
        assert_eq!(total(&no_tips, Some(1_000), Some(1)), None);
        assert_eq!(total(&no_tips, Some(1_000), Some(0)), Some((1_000, None)));
    }

    // Verifies: PMT-064.
    #[test]
    fn a_code_with_an_address_or_a_scheme_of_its_own_is_not_read() {
        for bad in [
            "",
            "https://a.example/x",
            "HTTP:a",
            "www.a.example",
            "x WWW.a",
            "tel:123",
            "a.b+c-1:x",
            "0002\u{0}",
            "javascript:x",
        ] {
            assert!(supported(bad).is_err(), "{bad}");
        }
        assert!(supported(&"1".repeat(513)).is_err());
        for good in ["000201", "123456", "till 7: north", "1:2"] {
            assert!(supported(good).is_ok(), "{good}");
        }
    }

    // Verifies: PMT-062.
    #[test]
    fn a_young_unverified_or_differently_named_merchant_is_warned_of() {
        use PaymentShopWarning::{CodeNameDiffers, EnteredNameDiffers, NewMerchant, Unverified};
        let rules = rules();
        assert_eq!(warnings(&rules, &shop(None), Some("ALPHA  bakery!")), []);
        let other = Shop {
            age_days: 29,
            verified: false,
            name_in_code: Some("Beta Bakery".to_owned()),
            ..shop(None)
        };
        let all = [NewMerchant, Unverified, CodeNameDiffers, EnteredNameDiffers];
        assert_eq!(warnings(&rules, &other, Some("Gamma")), all);
    }
}

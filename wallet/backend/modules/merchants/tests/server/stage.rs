// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The situations of the samples. A name is made of words with `+` between them; each word adds
//! something to the shop of the samples.

use serde_json::{Value, json};

use crate::seed::{
    APPLICATION, CASHIER, CODE, KEY, LINK, MANAGER, ME, MERCHANT, NOTICE, NUMBER, ONCE, ORDER,
    PAID, SHIFT, SHOP, TILL, WEBHOOK, moment, movement, now, reference, wallet,
};
use crate::world::World;

pub(crate) fn money(minor: i64) -> Value {
    json!({"currencyCode": "ETB", "minorUnits": minor.to_string()})
}

/// A receipt code of the form that the module makes: the number, then its check character.
pub(crate) fn receipt(number: u32) -> String {
    let letters = b"23456789BCDFGHJKLMNPQRSTVWXYZ";
    let number = usize::try_from(number).unwrap();
    let (high, low) = (number / 29, number % 29);
    let check = (high * 9 + low * 10) % 29;
    let end = [high, low, check].map(|place| char::from(letters[place]));
    format!("2222222{}", end.iter().collect::<String>())
}

pub(crate) fn owner() -> Value {
    json!({"at": now().to_string(), "person": ME, "party": ME,
        "rights": ["owner", "sell", "manage", "refund", "report", "user"]})
}

pub(crate) fn two() -> Value {
    json!({"at": now().to_string(),
        "staff": ["stf_01jv000000e00800000000000b", "stf_01jv000000e00800000000000k"]})
}

fn ids() -> Value {
    json!({"merchant": MERCHANT, "shop": SHOP, "till": TILL, "code": CODE, "number": NUMBER})
}

impl World {
    /// The application of the samples with the public name of the shop.
    pub(crate) fn applied(&self, kind: &str, class: &str) {
        let category = if class == "allowed" { "5411" } else { "7995" };
        let mut request = json!({
            "kind": format!("MERCHANT_KIND_{kind}"), "category": category,
            "publicName": "Corner Shop", "currency": "ETB", "shopName": "Main shop",
            "addressText": "Street 1", "language": "en",
        });
        if kind != "MICRO" {
            request["applicationId"] = json!(APPLICATION);
        }
        let given = json!({
            "ids": ids(), "class": class, "timing": "immediate", "review": false,
            "name": {"fold": "cornershop", "keys": ["cornershop"], "reserved": false,
                "similar": false},
        });
        self.change("apply", &owner(), &request, &given);
    }

    /// A merchant of somebody else, with the shop, till and link of the `foreign` samples.
    pub(crate) fn rival(&self) {
        let mut who = owner();
        who["person"] = json!(crate::seed::RIVAL);
        who["party"] = json!(crate::seed::RIVAL);
        let request = json!({
            "kind": "MERCHANT_KIND_MICRO", "category": "5411", "publicName": "River Bakery",
            "currency": "ETB", "shopName": "Bakery", "addressText": "Street 2", "language": "en",
        });
        let other = |id: &str| id.replace("0800000000000", "0900000000000");
        let ids = json!({"merchant": other(MERCHANT), "shop": other(SHOP), "till": other(TILL),
            "code": other(CODE), "number": "20000033"});
        let given = json!({
            "ids": ids, "class": "allowed", "timing": "immediate", "review": false,
            "name": {"fold": "riverbakery", "keys": ["riverbakery"], "reserved": false,
                "similar": false},
        });
        self.change("apply", &who, &request, &given);
        let request = json!({"merchantId": other(MERCHANT)});
        let given = json!({"wallet": wallet().to_string().replace("0800", "0900")});
        self.change("activate", &Self::itself(), &request, &given);
    }

    /// Approves the name, so that payers see it.
    pub(crate) fn name_approved(&self) {
        let request = json!({"merchantId": MERCHANT,
            "decision": "MERCHANT_DECISION_APPROVE", "reasonCode": "checked"});
        self.change("approve_name", &two(), &request, &Value::Null);
    }

    /// A merchant who sells.
    pub(crate) fn shop(&self) {
        self.applied("MICRO", "allowed");
        let given = json!({"wallet": wallet().to_string()});
        let request = json!({"merchantId": MERCHANT});
        self.change("activate", &Self::itself(), &request, &given);
        self.name_approved();
    }

    pub(crate) fn access(&self, person: &str, role: &str, rights: &[&str]) {
        let rights: Vec<String> = rights
            .iter()
            .map(|r| format!("MERCHANT_RIGHT_{r}"))
            .collect();
        let request = json!({
            "merchantId": MERCHANT, "shopId": SHOP, "partyId": person,
            "role": format!("MERCHANT_ROLE_{role}"), "rights": rights,
            "refundLimit": money(5000), "refundDayLimit": money(8000),
        });
        self.change("give_access", &owner(), &request, &json!({"fresh": true}));
    }

    pub(crate) fn shift(&self, person: &str) {
        let mut who = owner();
        who["person"] = json!(person);
        let request = json!({"merchantId": MERCHANT, "tillId": TILL});
        self.change("open_shift", &who, &request, &Value::Null);
    }

    /// A payment that `movement` has completed.
    pub(crate) fn paid(&self, number: u32, code: Option<&str>, amount: i64) {
        self.paid_by("pty_01jv000000e00800000000000z", number, code, amount);
    }

    fn paid_by(&self, payer: &str, number: u32, code: Option<&str>, amount: i64) {
        let mut request = json!({
            "movementId": movement(number).to_string(), "merchantId": MERCHANT, "shopId": SHOP,
            "amount": amount, "tip": 0, "fee": 10, "tax": 2, "currency": "ETB",
            "reference": reference(number), "state": "completed",
            "payer": payer,
        });
        if let Some(code) = code {
            request["codeId"] = json!(code);
        }
        if code != Some(LINK) && code != Some(ORDER) {
            request["tillId"] = json!(TILL);
        }
        let receipt = receipt(number);
        self.change(
            "note_payment",
            &Self::itself(),
            &request,
            &json!({"receipt": receipt}),
        );
    }

    pub(crate) fn link(&self, id: &str, uses: u32) {
        let request = json!({
            "merchantId": MERCHANT, "shopId": SHOP, "kind": "MERCHANT_LINK_KIND_MANUAL",
            "uses": uses, "amount": money(1000), "expiresAt": moment(86_400),
        });
        self.change(
            "create_link",
            &owner(),
            &request,
            &json!({"ids": {"link": id}}),
        );
    }

    pub(crate) fn once(&self) {
        let request = json!({"merchantId": MERCHANT, "tillId": TILL, "amount": money(1500),
            "reference": "order-7"});
        let given = json!({"ids": {"code": ONCE}, "expiresAt": moment(300)});
        self.change("create_code", &owner(), &request, &given);
    }

    pub(crate) fn api_key(&self, environment: &str) {
        self.api_key_with(environment, "A");
        self.named("api_key", KEY);
    }

    fn api_key_with(&self, environment: &str, letter: &str) {
        let request = json!({
            "merchantId": MERCHANT, "shopId": SHOP,
            "environment": format!("MERCHANT_ENVIRONMENT_{environment}"), "name": "server",
            "publicKey": letter.repeat(60), "addresses": ["192.0.2.0/24"],
            "scopes": ["MERCHANT_SCOPE_CREATE", "MERCHANT_SCOPE_READ", "MERCHANT_SCOPE_CANCEL",
                "MERCHANT_SCOPE_REFUND"],
            "returnAddresses": ["https://shop.example.test/back"], "requestsPerMinute": 3,
            "paymentLimit": money(100_000), "dayLimit": money(150_000),
            "validTo": moment(86_400 * 30),
        });
        self.change(
            "create_key",
            &owner(),
            &request,
            &json!({"overlapSeconds": 604_800}),
        );
    }

    pub(crate) fn order(&self, reference: &str) {
        self.order_as(reference, ORDER);
    }

    fn order_as(&self, reference: &str, id: &str) {
        let who = json!({"at": now().to_string(), "shop": SHOP, "key": KEY});
        let request = json!({
            "orderReference": reference, "amount": money(2000),
            "returnAddress": "https://shop.example.test/back?order=1", "expiresIn": 900,
            "language": "en",
        });
        let given = json!({"ids": {"link": id}, "expiresAt": moment(900),
            "zone": "Africa/Addis_Ababa", "receipt": "3333333333", "web": "https://pay.example.test/"});
        self.change("create_online", &who, &request, &given);
    }

    pub(crate) fn webhook(&self, environment: &str) {
        let events = [
            "payment.paid",
            "payment.failed",
            "payment.expired",
            "refund.done",
        ];
        let request = json!({
            "merchantId": MERCHANT, "shopId": SHOP, "active": true,
            "environment": format!("MERCHANT_ENVIRONMENT_{environment}"),
            "address": "https://shop.example.test/notices", "events": events,
        });
        self.change("put_webhook", &owner(), &request, &Value::Null);
    }

    pub(crate) fn dispute(&self, number: u32) {
        let request = json!({"disputeId": format!("dsp_01jv000000e0080000000000{number:02}"),
            "movementId": movement(number).to_string(), "reasonCode": "goods_missing",
            "amount": 500});
        let given = json!({"deadline": moment(604_800), "least": 3, "ratio": 10_000});
        self.change("open_dispute", &Self::itself(), &request, &given);
    }

    pub(crate) fn state(&self, state: &str) {
        let request = json!({"merchantId": MERCHANT, "reasonCode": "checked",
            "status": format!("MERCHANT_STATE_{state}")});
        self.change("set_status", &two(), &request, &Value::Null);
    }

    #[allow(clippy::too_many_lines, reason = "one line for each word")]
    fn add(&self, word: &str) {
        match word {
            "new" => {}
            "applied" => self.applied("SOLE_TRADER", "allowed"),
            "restricted_kind" => self.applied("SOLE_TRADER", "restricted"),
            "identified" => {
                let news = json!({"applicationId": APPLICATION, "completed": true});
                self.change("identified", &Self::itself(), &news, &Value::Null);
            }
            "offered" => {
                let request = json!({"merchantId": MERCHANT,
                    "documentRef": "00000000-0000-4000-8000-000000000011", "version": "v1"});
                self.change(
                    "accept_contract",
                    &owner(),
                    &request,
                    &json!({"contract": "v1"}),
                );
            }
            "shop" => self.shop(),
            "cashier" => self.access(CASHIER, "CASHIER", &["SELL"]),
            "rival" => self.rival(),
            "manager" => self.access(MANAGER, "MANAGER", &["SELL", "REFUND", "MANAGE"]),
            "shift" => {
                self.shift(ME);
                self.named("shift", SHIFT);
            }
            "link" => self.link(LINK, 1),
            "links" => self.link(LINK, 5),
            "once" => self.once(),
            // The caller of the samples has paid itself.
            "mine" => self.paid_by(ME, 2, None, 1000),
            "paid" => {
                self.paid(1, None, 1000);
                self.named("payment", PAID);
            }
            "old" => self
                .clock
                .set(kit_ids::Instant::parse(&moment(86_400 * 40)).unwrap()),
            "dispute" => {
                self.dispute(1);
                self.named("dispute_notice", NOTICE);
            }
            "key_test" => self.api_key("TEST"),
            "key" => self.api_key("LIVE"),
            "webhook" => {
                self.webhook("LIVE");
                self.named("webhook", WEBHOOK);
            }
            "order" => self.order("A-1"),
            "ordered" => {
                self.order("A-1");
                self.paid(2, Some(ORDER), 2000);
            }
            // The application is that of a company for which the person does not speak.
            "others" => {
                let party = kit_ids::PartyId::parse(crate::seed::RIVAL).unwrap();
                let application = merchants::Application {
                    party,
                    for_merchant: true,
                };
                let mut outside = self.outside.state();
                outside.application = Some(application);
                outside.turned.insert("has_right");
            }
            "till2" => {
                let request = json!({"merchantId": MERCHANT, "shopId": SHOP, "sound": false,
                    "spoken": false});
                let ids = json!({"till": TILL.replace("00t", "00v"), "number": "20000022",
                    "code": CODE.replace("00q", "00r")});
                let given = json!({"ids": ids, "tillsMax": 3});
                self.change("add_till", &owner(), &request, &given);
            }
            "shops" => {
                for end in ["x", "y"] {
                    let request = json!({"merchantId": MERCHANT, "name": "Another shop",
                        "addressText": "Street 4", "language": "en"});
                    let ids = json!({"shop": SHOP.replace("00s", &format!("00{end}"))});
                    let given = json!({"ids": ids, "shopsMax": 3});
                    self.change("add_shop", &owner(), &request, &given);
                }
            }
            "dispute2" => {
                self.paid(3, None, 1000);
                self.dispute(3);
                self.named("dispute_notice", &NOTICE.replace("a2", "a6"));
            }
            "key2" => {
                self.api_key_with("TEST", "B");
                self.named("api_key", &KEY.replace("a3", "a7"));
            }
            "webhook2" => {
                self.webhook("TEST");
                self.named("webhook", &WEBHOOK.replace("a4", "a8"));
            }
            "order2" => self.order_as("A-2", &ORDER.replace("00w", "00x")),
            "reserve" => self.outside.state().funds.reserve = 500,
            "funds" => self.outside.state().funds.unsettled = 1_000_000,
            "suspended" => self.state("SUSPENDED"),
            "restricted" => self.state("RESTRICTED"),
            word => {
                let turn = |list: &[&'static str]| list.iter().find(|w| **w == word).copied();
                let turned = turn(&[
                    "charge_refused",
                    "batches_known",
                    "end_payout_known",
                    "quote_known",
                ]);
                self.outside.state().turned.insert(turned.unwrap());
            }
        }
    }
}

pub(crate) async fn stage(given: String) -> World {
    let world = World::new().await;
    for word in given.split('+').filter(|word| !word.is_empty()) {
        world.add(word);
    }
    world.settle();
    world
}

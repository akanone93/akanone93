// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `merchants` and what it asks of `parties`, `wallets` and `risk`. It asks
//! `settlement` for batches and the end of a payout account; the cards wait for a processor.

use core::future::Future;
use std::sync::Arc;

use kit_contract::Beside;
use kit_contract::shared::queue::QueueKind;
use kit_contract::shared::{closure, wallet_use};
use kit_contract::{FilePart, Module, Token, Value, Wire as _};
use kit_db::Database;
use kit_ids::{
    ApplicationId, Instant, MerchantId, MovementId, PartyId, QuoteId, Random, StaffId, SystemClock,
    WalletId, WebBase,
};
use kit_money::Money;
use kit_program::alerts::Alerts;
use kit_program::ask::NotDone;
use kit_program::config::ConfigFault;
use kit_program::ground::PerCall;
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use merchants::{
    Answer, Application, Authority, BatchAsk, Batches, CardNews, Charge, Errand, Funds,
    MerchantBatch, MerchantBatchLine, MerchantModule, Moved, Notice, Outside, Paper, PaperRule,
    RefundOrder, RiskValues, Sale, Stand, Started, TillSale, Unanswered, Values,
};
use serde_json::json;

use crate::around::Around;
use crate::net::{Days, GET_FOR_MERCHANT, Net, Opening, referred, step, text};
use rulings::{self, Trade};
use standing::absent;
use standing::{Chosen, House};

/// Everything around `merchants`.
struct Peers {
    net: Arc<Net>,
    alerts: Alerts,
    values: Values,
}

const PAGE: u32 = 50;

fn values(chosen: &Chosen, house: &House, own: Trade) -> Result<Values, StartFault> {
    let seconds = |key| chosen.seconds(key);
    let count = |key| chosen.count(key);
    let web = WebBase::parse(&house.web);
    let schedule = chosen.spans("merchant.webhookSchedule");
    let schedule = schedule.iter().map(|wait| u32::try_from(wait.as_secs()));
    let invalid = ConfigFault::Invalid("merchant.webhookSchedule", "spans");
    Ok(Values {
        // Without the document of the categories nobody becomes a merchant.
        categories: own.categories,
        reserved_names: own.reserved_names,
        contract_version: own.contract_version,
        settles_at_once: false,
        receipts: paper_rule(chosen, "receipt"),
        credit_notes: paper_rule(chosen, "credit_note"),
        presented_max: chosen.minor_at(
            "merchant.presentedNoApprovalMax",
            0,
            house.currency.decimals(),
        ),
        national: Vec::new(),
        shops_max: count("merchant.shopsMax")?,
        tills_max: count("merchant.tillsMax")?,
        shift_seconds: seconds("merchant.shiftMax")?,
        code_seconds: seconds("merchant.dynamicCodeLifetime")?,
        link_seconds: seconds("merchant.linkLifetimeMax")?,
        refund_seconds: seconds("merchant.refundPeriod")?,
        price_list_max: count("merchant.priceListMax")?,
        new_seconds: seconds("merchant.newMerchantDays")?,
        dispute_ratio_ppm: count("merchant.disputeRatioMax")?.saturating_mul(10_000),
        dispute_least: 3,
        // Until the document names thresholds, every sale of an unusual day is reported.
        risk: own.risk.unwrap_or(RiskValues {
            growth_floor: 0,
            growth_times: 2,
            refund_floor: 0,
            refund_share_ppm: 0,
        }),
        evidence_seconds: seconds("merchant.evidencePeriod")?,
        key_overlap_seconds: seconds("merchant.keyOverlapMax")?,
        webhook_schedule: schedule.collect::<Result<_, _>>().map_err(|_| invalid)?,
        notice_seconds: seconds("merchant.noticeKept")?,
        ussd_history: count("merchant.ussdHistory")?,
        page: PAGE,
        zone: house.zone_name.clone(),
        country: house.country.clone(),
        town: house.town.clone(),
        web: web.map_err(|_| ConfigFault::Invalid("webAddress", "an HTTPS address"))?,
    })
}

/// What the country asks for papers of this kind: `receipt`, `receipt before 48_hours` or
/// `receipt after 24_hours`. Where the entry cannot be read, the paper waits for the authority.
fn paper_rule(chosen: &Chosen, kind: &str) -> PaperRule {
    const KEY: &str = "taxes.documents";
    if chosen.law_says_none(KEY) {
        return PaperRule::Free;
    }
    let entries = chosen.law_words(KEY);
    let of_kind = |entry: &&String| entry.split_whitespace().next() == Some(kind);
    let Some(entry) = entries.iter().find(of_kind) else {
        let silent = entries.is_empty();
        return if silent {
            PaperRule::Before(None)
        } else {
            PaperRule::Free
        };
    };
    let words: Vec<&str> = entry.split_whitespace().skip(1).collect();
    let hours = |text: &str| text.strip_suffix("_hours")?.parse().ok().filter(|h| *h > 0);
    match words.as_slice() {
        ["after", time] => hours(time).map_or(PaperRule::Before(None), PaperRule::After),
        ["before", time] => PaperRule::Before(hours(time)),
        _ => PaperRule::Before(None),
    }
}

fn down(_: NotDone) -> Unanswered {
    Unanswered
}

/// The fields of this name, as they came; one that is missing is left out and then refused by
/// the reader where it is needed.
fn fields(value: &Value, names: &[(&str, &str)]) -> Value {
    let found = names.iter().filter_map(|(name, of)| {
        let field = value.get(of).filter(|field| !field.is_null())?;
        Some(((*name).to_owned(), field.clone()))
    });
    Value::Object(found.collect())
}

/// A batch of `settlement` as the merchant sees it.
fn batch(value: &Value) -> Option<MerchantBatch> {
    let state = value.get("state")?.as_str()?;
    let state = state.strip_prefix("SETTLEMENT_BATCH_STATE_")?;
    let mut found = fields(
        value,
        &[
            ("batchId", "id"),
            ("businessDate", "businessDate"),
            ("gross", "gross"),
            ("fees", "fees"),
            ("taxes", "taxes"),
            ("refunds", "refunds"),
            ("payout", "payout"),
        ],
    );
    let all = found.as_object_mut()?;
    all.insert("state".to_owned(), state.to_ascii_lowercase().into());
    MerchantBatch::accept(found).ok()
}

/// A line of a batch as the merchant sees it.
fn line(value: &Value) -> Option<MerchantBatchLine> {
    let same = [
        "movementId",
        "reference",
        "orderReference",
        "gross",
        "fee",
        "tax",
        "net",
    ];
    MerchantBatchLine::accept(fields(value, &same.map(|name| (name, name)))).ok()
}

/// A payment or a refund as the engine tells it. An answer that is not understood is none, and the
/// news comes again.
fn moved(facts: &Value, asked: MovementId) -> Option<Moved> {
    let word = |name| text(facts, name);
    let money = |name: &str| Money::accept(facts.get(name)?.clone()).ok();
    if word("movementId")? != asked.to_string() {
        return None;
    }
    let stand = match word("state")?.strip_prefix("MOVEMENT_STATE_")? {
        "COMPLETED" => Stand::Completed,
        "REFUSED" | "FAILED" | "CANCELLED" | "EXPIRED" => Stand::NotPaid,
        _ => Stand::Running,
    };
    match word("movementType")?.as_str() {
        "refund" => Some(Moved::Refund {
            quote: Some(word("quoteId")?.parse().ok()?),
            refund: None,
            stand,
        }),
        "merchant_payment" => {
            let amount = money("amount")?;
            let (fee, tax) = (money("fee")?, money("tax")?);
            let same = [fee, tax].iter().all(|m| m.currency() == amount.currency());
            same.then_some(())?;
            Some(Moved::Sale(Box::new(Sale {
                merchant: word("merchantId")?.parse().ok()?,
                place: word("place").map(|place| referred(&place)),
                method: None,
                key: None,
                amount: amount.minor_units(),
                // The engine is told of no tip, so that none is taken for a part of the amount.
                tip: 0,
                fee: fee.minor_units(),
                tax: tax.minor_units(),
                currency: amount.currency().code().to_owned(),
                reference: Some(word("reference")?),
                payer: word("payerPartyId").map(|id| id.parse()).transpose().ok()?,
                stand,
                started_at: Instant::parse(&word("createdAt")?).ok()?,
            })))
        }
        _ => None,
    }
}

/// What a relation of a cashier gives. The larger rights of a person of the shop are not told
/// to this port, so that nobody gets them here.
const CASHIER: &[&str] = &["shop.sell"];

impl Outside for Peers {
    async fn values(&self) -> Answer<Values> {
        core::future::ready(Ok(self.values.clone())).await
    }

    async fn has_right(&self, person: PartyId, place: &str, right: &str) -> Answer<bool> {
        let person = person.to_string();
        self.net.right(&person, place, right).await.map_err(down)
    }

    async fn own_record(&self, staff: StaffId, party: PartyId) -> Answer<bool> {
        let party = party.to_string();
        self.net.own_record(staff, &party).await.map_err(down)
    }

    async fn application(&self, application: ApplicationId) -> Answer<Option<Application>> {
        let found = self.net.applied(&application.to_string()).await;
        Ok(found.map_err(down)?.and_then(|found| {
            Some(Application {
                party: found.party?,
                for_merchant: found.counts(),
            })
        }))
    }

    async fn known(&self, party: PartyId) -> Answer<bool> {
        let found = self.net.masked(&party.to_string()).await.map_err(down)?;
        Ok(found.is_some_and(|party| party.active() && party.level > 0))
    }

    absent! { Err(Unanswered) =>
        funds(MerchantId, Option<WalletId>) -> Answer<Funds>;
        pay_out(&str, MerchantId) -> Answer<()>;
        quote_refund(&RefundOrder) -> Answer<Option<QuoteId>>;
        send_refund(&RefundOrder) -> Answer<Option<MovementId>>;
        charge_customer(&TillSale, &Token, bool) -> Answer<Started>;
        charged(&str) -> Answer<Charge>;
        start_card(&TillSale) -> Answer<Started>;
        card(&str) -> Answer<CardNews>;
        book_card(&str, &str, i64) -> Answer<MovementId>;
        deliver(&Notice) -> Answer<u16>;
        register_paper(&Paper) -> Answer<Authority>;
        poster(&str, &str, &str, u32) -> Answer<Option<(FilePart, bool)>>;
    }

    /// A movement that is for no merchant is told to none.
    async fn moved(&self, movement: MovementId) -> Answer<Option<Moved>> {
        let body = json!({"movementId": movement.to_string()});
        match self.net.read(GET_FOR_MERCHANT, body).await {
            Ok(answer) => {
                let facts = answer.get("facts").ok_or(Unanswered)?;
                moved(facts, movement).map(Some).ok_or(Unanswered)
            }
            Err(fault) if fault.is(4) => Ok(None),
            Err(_) => Err(Unanswered),
        }
    }

    async fn wants_review(&self, party: PartyId) -> Answer<bool> {
        let settled = self.net.rated_low(&party.to_string()).await;
        settled.map(|settled| !settled).map_err(down)
    }

    async fn end_payout(&self, merchant: MerchantId, destination: &str) -> Answer<bool> {
        let merchant = merchant.to_string();
        let ended = self.net.end_payout(&merchant, destination).await;
        ended.map_err(down)
    }

    async fn batches(
        &self,
        merchant: MerchantId,
        party: PartyId,
        ask: &BatchAsk,
    ) -> Answer<Option<Batches>> {
        let (merchant, party) = (merchant.to_string(), party.to_string());
        let page = ask.page.as_deref();
        let found = if let Some(id) = ask.batch {
            let id = id.to_string();
            let one = self.net.batch(&merchant, &party, &id, page);
            one.await.map_err(down)?
        } else {
            let (from, to) = (ask.from.as_deref(), ask.to.as_deref());
            let all = self.net.batches(&merchant, &party, Days { from, to, page });
            Some(all.await.map_err(down)?)
        };
        let Some(found) = found else {
            return Ok(None);
        };
        let batches = found.batches.iter().map(batch);
        let lines = found.lines.iter().map(line);
        Ok(Some(Batches {
            batches: batches.collect::<Option<_>>().ok_or(Unanswered)?,
            lines: lines.collect::<Option<_>>().ok_or(Unanswered)?,
            next: found.next,
        }))
    }

    async fn open_wallet(
        &self,
        owner: PartyId,
        merchant: MerchantId,
        currency: &str,
        evidence: &[String],
    ) -> Answer<WalletId> {
        let (owner, merchant) = (owner.to_string(), merchant.to_string());
        let opening = Opening {
            kind: "MERCHANT",
            purpose: "MAIN",
            currency,
            owner: &merchant,
            party: Some(&owner),
            owner_kind: "merchant",
            level: "none",
            evidence,
        };
        let key = step(&["open_wallet", &merchant, currency]).map_err(down)?;
        let made = self.net.open_wallet(&key, &opening).await.map_err(down)?;
        WalletId::parse(&made.id).map_err(|_| Unanswered)
    }

    async fn related(&self, payer: PartyId, party: PartyId) -> Answer<bool> {
        let (payer, party) = (payer.to_string(), party.to_string());
        self.net.related(&payer, &party).await.map_err(down)
    }

    async fn errand(&self, name: &str, errand: &Errand) -> Answer<()> {
        let done = match errand {
            Errand::RiskCase { merchant, reason } => {
                self.net.fraud_case(name, merchant, &[], reason).await
            }
            Errand::Relation { party, shop, held } => {
                let both = (party.as_str(), shop.as_str());
                if *held {
                    self.net.hold("CASHIER_OF", both, CASHIER).await.map(|_| ())
                } else {
                    self.net.let_go("CASHIER_OF", both).await
                }
            }
            Errand::CloseWallet { wallet } => {
                match self.net.end_wallet(wallet, "merchant_ended").await {
                    Ok(true) => Ok(()),
                    // It stays open until its money has left.
                    Ok(false) => Err(NotDone::NotSent),
                    Err(fault) => Err(fault),
                }
            }
            Errand::Review { merchant, reason } => {
                let work = crate::net::review(QueueKind::MerchantReview, merchant, reason, name);
                match work {
                    Some(item) => self.net.asking().queue_put(item).await,
                    None => Err(NotDone::NotSent),
                }
            }
            // The texts of `messages` and the disputes have no operation for this module.
            Errand::Tell { .. } | Errand::Dispute { .. } => Err(NotDone::NotSent),
        };
        done.map_err(down)
    }

    async fn verifies(&self, public_key: &str, text: &str, signature: &[u8]) -> Answer<bool> {
        let signed = crate::signed::p256(public_key, text, signature);
        core::future::ready(Ok(signed)).await
    }

    async fn alert(&self, what: &'static str) {
        self.alerts.raise(what);
        core::future::ready(()).await;
    }
}

pub(crate) async fn serve(
    mut common: Common,
    database: Database,
    around: Around,
    _: &ModuleKeys,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    common.delivers::<merchants::MerchantEvent>(&database, &around.alerts)?;
    let jobs = common.jobs(Module::Merchants, &database, &around.alerts, &random);
    common
        .check(
            merchants::Storage,
            &database,
            random.as_ref(),
            merchants::QUERIES,
        )
        .await?;
    let register = include_str!("../../../../registers/settings/merchants.json");
    let random_of = random.clone();
    let module = around.live_released(register, move |around, chosen, release| {
        let house = House::of(&around.own, release)?;
        let peers = Peers {
            values: values(chosen, &house, rulings::trade(release.all())?)?,
            net: around.net.clone(),
            alerts: around.alerts.clone(),
        };
        let module = MerchantModule::new(peers, Arc::new(SystemClock), random_of.clone());
        Ok(module)
    })?;
    let module = Arc::new(module);
    let inbox = crate::news::to_merchants(module.clone());
    common.receives(Module::Merchants, &database, inbox);
    let work = kit_program::jobs!(jobs, module;
        take_paper_rules => |ctx| done(module.now().take_paper_rules(&mut ctx).await);
        tend => |ctx| done(module.now().tend(&mut ctx).await);
        watch_sales => |ctx| done(module.now().watch_sales(&mut ctx).await);
    );
    let offer = Offer {
        database,
        module: merchants::Storage,
        service: "wallet.v1.MerchantService",
        operations: merchants::OPERATIONS,
        door: move |host: PerCall<merchants::Storage>| {
            let held = module.now();
            let shared = Beside(
                closure::DbDoor(held.clone(), host.clone()),
                wallet_use::DbDoor(held.clone(), host.clone()),
            );
            Beside(merchants::DbDoor(held, host), shared)
        },
    };
    let shared = &[closure::OPERATIONS, wallet_use::OPERATIONS];
    Box::pin(common.serve_sharing(offer, shared, random, work)).await
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::net::referring;

    const REGISTER: &str = include_str!("../../../../registers/settings/merchants.json");

    // Verifies: MER-100, CFG-113.
    #[test]
    fn the_country_says_which_papers_wait_for_the_authority() {
        let base = include_str!("../../../../countries/xb/pack.json");
        let own = include_str!("../../../../countries/xu/pack.json");
        let of = |value: serde_json::Value, kind: &str| {
            let pack = Chosen::pack_with(own, &[("taxes.documents", value)]).unwrap();
            paper_rule(&Chosen::of_pack(REGISTER, &pack, Some(base)).unwrap(), kind)
        };
        assert_eq!(of(json!("none"), "receipt"), PaperRule::Free);
        assert_eq!(of(json!(["invoice"]), "receipt"), PaperRule::Free);
        assert_eq!(
            of(json!(["invoice", "receipt"]), "receipt"),
            PaperRule::Before(None)
        );
        let timed = json!(["receipt before 48_hours", "credit_note after 24_hours"]);
        assert_eq!(of(timed.clone(), "receipt"), PaperRule::Before(Some(48)));
        assert_eq!(of(timed, "credit_note"), PaperRule::After(24));
        // What cannot be read is never a leave.
        for wrong in [
            "receipt after",
            "receipt after soon",
            "receipt after 0_hours",
            "receipt later",
        ] {
            assert_eq!(
                of(json!([wrong]), "receipt"),
                PaperRule::Before(None),
                "{wrong}"
            );
        }
        let unread = Chosen::delivered(REGISTER).unwrap();
        assert_eq!(paper_rule(&unread, "receipt"), PaperRule::Before(None));
    }

    // Verifies: MER-050, MER-051, ARC-105.
    #[test]
    fn a_payment_or_refund_is_read_as_the_engine_tells_it_and_nothing_is_guessed() {
        let id = "mov_01m8qedc00e008000000000001";
        let asked = MovementId::parse(id).unwrap();
        let money = |units: &str| json!({"currencyCode": "XAF", "minorUnits": units});
        let facts = json!({"movementId": id, "reference": "K7QM-4T2X-9PW",
            "movementType": "merchant_payment", "state": "MOVEMENT_STATE_COMPLETED",
            "merchantId": "mer_01jv000000e00800000000000a", "place": "TIL-01JV00-0000E0-080000-000000-0A",
            "quoteId": "qte_01m8qedc00e008000000000001", "amount": money("500"),
            "fee": money("5"), "tax": money("1"), "createdAt": "2026-12-01T09:15:04.120Z"});
        let sale = match moved(&facts, asked) {
            Some(Moved::Sale(sale)) => Some(sale),
            _ => None,
        };
        let sale = sale.unwrap();
        assert_eq!((sale.amount, sale.fee, sale.tax), (500, 5, 1));
        let till = "til_01jv000000e00800000000000a";
        assert_eq!(sale.place.as_deref(), Some(till));
        // What `payments` sends comes back, and the engine takes it as a reference.
        assert_eq!(referred(&referring(till)), till);
        for id in [till, "0192f0c1-2345-7abc-8def-0123456789ab"] {
            let sent = referring(id);
            let fits = |b: u8| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-';
            assert!(sent.len() <= 35 && sent.bytes().all(fits), "{sent}");
            assert!(kit_contract::Code::parse(&sent).is_ok(), "{sent}");
        }
        assert_eq!((sale.stand, sale.payer), (Stand::Completed, None));
        let with = |name: &str, value: Value| {
            let mut other = facts.clone();
            let fields = other.as_object_mut().unwrap();
            fields.insert(name.to_owned(), value);
            moved(&other, asked)
        };
        // A state that is not final shows no money.
        for (state, stand) in [("AUTHORISED", Stand::Running), ("EXPIRED", Stand::NotPaid)] {
            let found = with("state", json!(format!("MOVEMENT_STATE_{state}")));
            assert!(matches!(found, Some(Moved::Sale(sale)) if sale.stand == stand));
        }
        let back = with("movementType", json!("refund"));
        assert!(matches!(back, Some(Moved::Refund { quote: Some(_), .. })));
        let other = json!({"currencyCode": "USD", "minorUnits": "5"});
        for (name, value) in [
            ("fee", other),
            ("amount", Value::Null),
            ("state", json!("COMPLETED")),
            ("movementType", json!("p2p_transfer")),
            ("movementId", json!("mov_01m8qedc00e008000000000002")),
            ("payerPartyId", json!("somebody")),
        ] {
            assert!(with(name, value).is_none(), "{name}");
        }
    }
}

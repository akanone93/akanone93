// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `merchants` and what it asks of `parties`, `wallets` and `risk`. Payouts and
//! batches wait for the program of `settlement`, the cards for a processor.

use core::future::Future;
use std::sync::Arc;

use kit_contract::{FilePart, Module, Token};
use kit_db::Database;
use kit_ids::{
    ApplicationId, MerchantId, MovementId, PartyId, QuoteId, Random, StaffId, SystemClock,
    WalletId, WebBase,
};
use kit_program::alerts::Alerts;
use kit_program::ask::NotDone;
use kit_program::config::ConfigFault;
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use merchants::{
    Answer, Application, BatchAsk, Batches, CardNews, Charge, Errand, Funds, MerchantModule, Moved,
    Notice, Outside, RefundOrder, RiskValues, Started, TillSale, Unanswered, Values,
};

use crate::absent::absent;
use crate::around::Around;
use crate::net::{Net, Opening, step};
use standing::{Chosen, House};

/// Everything around `merchants`.
struct Peers {
    net: Arc<Net>,
    alerts: Alerts,
    values: Values,
}

const PAGE: u32 = 50;

fn values(chosen: &Chosen, house: &House) -> Result<Values, StartFault> {
    let seconds = |key| chosen.seconds(key);
    let count = |key| chosen.count(key);
    let web = WebBase::parse(&house.web);
    let schedule = chosen.spans("merchant.webhookSchedule");
    let schedule = schedule.iter().map(|wait| u32::try_from(wait.as_secs()));
    let invalid = ConfigFault::Invalid("merchant.webhookSchedule", "spans");
    Ok(Values {
        // The categories, the contract and the reserved names are documents of
        // `configuration`; without a category nobody becomes a merchant.
        categories: Vec::new(),
        reserved_names: Vec::new(),
        contract_version: String::new(),
        settles_at_once: false,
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
        // A document as well: until it is there, every sale of an unusual day is reported.
        risk: RiskValues {
            growth_floor: 0,
            growth_times: 2,
            refund_floor: 0,
            refund_share_ppm: 0,
        },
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

fn down(_: NotDone) -> Unanswered {
    Unanswered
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

    async fn known(&self, party: PartyId) -> Answer<bool> {
        let found = self.net.masked(&party.to_string()).await.map_err(down)?;
        Ok(found.is_some_and(|party| party.active() && party.level > 0))
    }

    absent! { Err(Unanswered) =>
        application(ApplicationId) -> Answer<Option<Application>>;
        wants_review(PartyId) -> Answer<bool>;
        own_record(StaffId, PartyId) -> Answer<bool>;
        funds(MerchantId, Option<WalletId>) -> Answer<Funds>;
        pay_out(&str, MerchantId) -> Answer<()>;
        end_payout(&str, PartyId, &str) -> Answer<bool>;
        batches(PartyId, &BatchAsk) -> Answer<Option<Batches>>;
        moved(MovementId) -> Answer<Option<Moved>>;
        quote_refund(&RefundOrder) -> Answer<Option<QuoteId>>;
        send_refund(&RefundOrder) -> Answer<Option<MovementId>>;
        charge_customer(&TillSale, &Token, bool) -> Answer<Started>;
        charged(&str) -> Answer<Charge>;
        start_card(&TillSale) -> Answer<Started>;
        card(&str) -> Answer<CardNews>;
        book_card(&str, &str, i64) -> Answer<MovementId>;
        deliver(&Notice) -> Answer<u16>;
        poster(&str, &str, &str, u32) -> Answer<Option<(FilePart, bool)>>;
    }

    async fn open_wallet(
        &self,
        owner: PartyId,
        merchant: MerchantId,
        currency: &str,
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
            // The queues of staff, the texts of `messages` and the disputes have no operation
            // for this module.
            Errand::Review { .. } | Errand::Tell { .. } | Errand::Dispute { .. } => {
                Err(NotDone::NotSent)
            }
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
    let module = around.live(register, move |around, chosen, house| {
        let peers = Peers {
            values: values(chosen, &house)?,
            net: around.net.clone(),
            alerts: around.alerts.clone(),
        };
        let module = MerchantModule::new(peers, Arc::new(SystemClock), random_of.clone());
        Ok(module)
    })?;
    let work = kit_program::jobs!(jobs, module;
        tend => |ctx| done(module.now().tend(&mut ctx).await);
        watch_sales => |ctx| done(module.now().watch_sales(&mut ctx).await);
    );
    let offer = Offer {
        database,
        module: merchants::Storage,
        service: "wallet.v1.MerchantService",
        operations: merchants::OPERATIONS,
        door: move |host| merchants::DbDoor(module.now(), host),
    };
    Box::pin(common.serve(offer, random, work)).await
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `payments` and what it asks of `movement`, `merchants`, `parties` and `wallets`.

use core::future::Future;
use std::sync::Arc;

use kit_contract::Beside;
use kit_contract::shared::{closure, wallet_use};
use kit_contract::{Admitted, Declared, Halted, Module, Wire as _};
use kit_db::Database;
use kit_errors::GeneralError;
use kit_ids::{CalendarDate, Clock as _, PartyId, Random, SystemClock};
use kit_jobs::Step;
use kit_money::{Currency, Money};
use kit_program::alerts::Alerts;
use kit_program::ask::{NotDone, confirmation};
use kit_program::ground::PerCall;
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use payments::{
    Answered, AutoTerms, BillFound, BillerPayment, Billers, DebitMandated, DebitNews, DebitOrder,
    DebitSent, DebitTerms, Debits, Down, Holder, ImportedBiller, ImportedProduct, Mandated,
    Mandates, Merchants, Messages, MovementNews, Operator, Outlets, Parties, PaymentModule,
    PaymentQuote, PaymentSource, Payments, ProgramTerms, QuoteAsk, Quoted, Resolved, Rules, RunAsk,
    RunRefusal, RunSent, Seat, ServeAsk, Settings, Shop, ShopRef, Staff, Standing,
};
use serde_json::{Value, json};

use crate::around::Around;
use crate::billers::Outdoors;
use crate::net::{
    self, Filled, Kind, Look, MandateBody, NO_MONEY, Net, Outside, QuoteBody, RESOLVE_CODE,
    STOPPED, Text, halted, keyed, minted, step, text, unsettled,
};
use standing::absent;
use standing::{Chosen, House};

/// Everything around `payments`.
struct Peers {
    net: Arc<Net>,
    house: House,
    alerts: Alerts,
    rules: Rules,
    /// The billers of the institution itself.
    billers: Vec<ImportedBiller>,
    outdoors: Outdoors,
}

const DAY: u64 = 86_400;

fn days(span: core::time::Duration) -> u32 {
    u32::try_from(span.as_secs().div_euclid(DAY)).unwrap_or(0)
}

fn rules(chosen: &Chosen, house: &House) -> Result<Rules, StartFault> {
    let term = |key| {
        let found = chosen.law_number(key).unwrap_or(0);
        u16::try_from(found).unwrap_or(u16::MAX)
    };
    let first = |all: Vec<u32>| all.first().copied().unwrap_or(0);
    let mut retries = chosen.spans("payment.tokenRetrySchedule");
    let then = core::time::Duration::from_mins(30);
    retries.retain(|wait| *wait < then);
    Ok(Rules {
        // What the pack leaves open is not allowed, and a term that it does not state is none.
        debits_allowed: chosen.law_flag("debits.allowed").unwrap_or(false),
        debits_without_confirmation: chosen
            .law_flag("debits.withoutConfirmation")
            .unwrap_or(false),
        debit_refund_days: term("debits.refundDays"),
        debit_unauthorised_months: term("debits.unauthorisedMonths"),
        debit_max: chosen
            .minor_at("payment.debitMax", 0, house.currency.decimals())
            .unwrap_or(0),
        // The longer of both: the customer is told earlier, never later.
        debit_notice_days: term("debits.noticeDays")
            .max(u16::try_from(chosen.count("payment.debitNotice")?).unwrap_or(1))
            .max(1),
        catalogue_refresh: chosen.span("payment.catalogueRefresh")?,
        catalogue_max_removal: chosen.count("payment.catalogueMaxRemoval")?,
        lookup_timeout: chosen.span("payment.lookupTimeout")?,
        lookups_per_hour: chosen.count("payment.lookupLimit")?,
        bill_lifetime: chosen.span("payment.billLifetime")?,
        failure_share: chosen.count("payment.billerFailureShare")?,
        minimum_sample: chosen.count("payment.billerMinimumSample")?,
        biller_window: chosen.span("payment.billerWindow")?,
        token_retries: retries,
        token_then: then,
        token_alert_age: chosen.span("payment.tokenAlertAge")?,
        token_retention: chosen.span("payment.tokenRetention")?,
        resends_per_day: chosen.count("payment.tokenResendLimit")?,
        reminder_lead_days: days(chosen.span("payment.reminderLead")?),
        favourites_max: chosen.count("payment.favouritesMax")?,
        saved_list_max: chosen.count("payment.savedListMax")?,
        favourite_list_max: chosen.count("payment.favouriteListMax")?,
        token_missing_retry: chosen.span("payment.tokenMissingRetry")?,
        auto_pay_notice_days: days(chosen.span("payment.autoPayNotice")?),
        auto_pay_minute: first(chosen.minutes("payment.autoPayTime")?),
        auto_pay_retry_minutes: chosen.minutes("payment.autoPayRetryTimes")?,
        auto_pay_pause_after: chosen.count("payment.autoPayPauseAfter")?,
        minute_of_day: 0,
        new_merchant_age_days: days(chosen.span("payment.newMerchantAge")?),
        tip_max_percent: chosen.count("payment.tipMax")?,
        programs_max: chosen.count("payment.programsMax")?,
        program_answer_time: chosen.span("payment.programAnswerTime")?,
        today: String::new(),
        languages: vec![house.language.clone()],
    })
}

fn down(_: NotDone) -> Down {
    Down
}

/// A source as the engine names it.
fn source(source: &PaymentSource) -> (&'static str, String) {
    match source {
        PaymentSource::WalletId(id) => ("wallet", id.to_string()),
        PaymentSource::AccountId(id) => ("linked_account", id.as_str().to_owned()),
    }
}

/// The outlet as `movement` is told of it.
fn seated(seat: &Seat) -> net::At<'_> {
    net::At {
        agent: seat.agent,
        outlet: seat.outlet,
        number: &seat.number,
        name: &seat.name,
    }
}

/// The destination: the merchant for a shop, otherwise the biller.
fn target(ask: &QuoteAsk) -> net::End<'_> {
    let kind = if ask.movement_type == "merchant_payment" {
        "merchant"
    } else {
        "biller"
    };
    (kind, &ask.biller_id)
}

fn news(found: &net::Standing) -> MovementNews {
    match found.state.as_str() {
        "COMPLETED" => MovementNews::Completed,
        "REFUSED" => MovementNews::Refused,
        "FAILED" => MovementNews::Failed,
        "CANCELLED" => MovementNews::Cancelled,
        "EXPIRED" => MovementNews::Expired,
        _ => MovementNews::Started,
    }
}

impl Peers {
    async fn offer(
        &self,
        key: [u8; 16],
        ask: &QuoteAsk,
        mandate: Option<(&str, u32)>,
        order: Option<&Value>,
    ) -> Result<Quoted, NotDone> {
        // The interface of the engine has no place that says how much of an amount is a tip.
        if ask.tip.is_some_and(|tip| tip.minor_units() != 0) {
            return Err(NotDone::NotSent);
        }
        let (kind, reference) = source(&ask.source);
        // `merchants` learns from it which code, link or till was paid (`MER-050`).
        let about = ask.shop.as_ref().map(|shop| &shop.code_id);
        let about = net::referring(about.unwrap_or(&ask.purchase_id));
        let body = QuoteBody {
            order,
            movement_type: ask.movement_type,
            source: (kind, &reference),
            destination: target(ask),
            amount: ask.amount,
            reference: Some(&about),
            mandate,
            parent: None,
            own: false,
            service_step: false,
            counter: ask.counter.as_ref().map(seated),
            counter_receiver: None,
        };
        let found = self.net.quote(&keyed(key)?, &body).await?;
        let quote = found
            .in_words("version")
            .and_then(|words| PaymentQuote::accept(words).ok());
        Ok(Quoted {
            source: ask.source.clone(),
            biller_id: ask.biller_id.clone(),
            shop: ask.shop.clone(),
            tip: ask.tip,
            quote: quote.ok_or_else(net::unread)?,
        })
    }
}

impl Outlets for Peers {
    async fn serve(&self, key: [u8; 16], ask: &ServeAsk) -> Result<Seat, Halted> {
        let body = net::ServeBody {
            counter: ask.counter.write(),
            service: if ask.airtime { "AIRTIME" } else { "BILLS" },
            quote: ask
                .quote
                .as_ref()
                .map(|q| (q.quote_id, [q.amount, q.fee, q.tax])),
        };
        let found = match keyed(key) {
            Ok(key) => self.net.serve(&key, body).await,
            Err(fault) => Err(fault),
        };
        let found = found.map_err(halted)?;
        Ok(Seat {
            outlet: ask.counter.outlet_id,
            agent: found.agent,
            number: found.number,
            name: found.name,
            float: found.float,
        })
    }
}

impl Billers for Peers {
    // A payment is asked for by the key of its order, which only the engine knows.
    absent! { Err(Down) => get_payment(&str) -> Answered<Option<BillerPayment>>; }

    /// An institution that names no connector of billers has none outside.
    async fn list_billers(&self) -> Answered<Vec<ImportedBiller>> {
        if self.net.connector(Kind::Biller).is_none() {
            return Ok(Vec::new());
        }
        let speaks = (self.house.language.as_str(), self.house.currency);
        Outdoors::list(&self.net, speaks).await.map_err(down)
    }

    async fn list_products(&self) -> Answered<Vec<ImportedProduct>> {
        if self.net.connector(Kind::Biller).is_none() {
            return Ok(Vec::new());
        }
        let found = Outdoors::products(&self.net, &self.house.language);
        found.await.map_err(down)
    }

    async fn validate_reference(&self, biller: &str, reference: &str) -> Answered<Option<Holder>> {
        let found = Outdoors::holder(&self.net, biller, reference);
        found.await.map_err(down)
    }

    async fn get_bill(&self, biller: &str, reference: &str) -> Answered<BillFound> {
        let found = Outdoors::bill(&self.net, biller, reference);
        found.await.map_err(down)
    }

    async fn operator_of(&self, number: &str) -> Answered<Option<Operator>> {
        let found = self.outdoors.operator(&self.net, number, SystemClock.now());
        found.await.map_err(down)
    }
}

impl Merchants for Peers {
    async fn resolve_code(&self, code: &str) -> Answered<Resolved> {
        let answer = match self.net.read(RESOLVE_CODE, json!({"code": code})).await {
            Ok(answer) => answer,
            // `CODE_NOT_PAYABLE`, `MERCHANT_NOT_AVAILABLE` and an unknown one.
            Err(fault) if [2106, 2105, 4].iter().any(|n| fault.is(*n)) => {
                return Ok(Resolved::NotPayable);
            }
            Err(_) => return Err(Down),
        };
        let target = answer.get("target").ok_or(Down)?;
        let need = |name: &str| text(target, name).ok_or(Down);
        let till_id = text(target, "tillId");
        let code_id = text(target, "codeId").or_else(|| text(target, "linkId"));
        let code_id = code_id.or_else(|| till_id.clone()).ok_or(Down)?;
        let live = need("environment")? == "MERCHANT_ENVIRONMENT_LIVE";
        if !live {
            return Ok(Resolved::NotPayable);
        }
        let amount = target.get("amount").cloned();
        let fixed = amount.map(Money::accept).transpose().map_err(|_| Down)?;
        Ok(Resolved::Shop(Box::new(Shop {
            merchant_id: need("merchantId")?,
            place: ShopRef {
                shop_id: need("shopId")?,
                till_id,
                code_id,
            },
            name: need("publicName")?,
            name_in_code: None,
            category: need("category")?,
            shop_name: Some(need("shopName")?),
            // The answer says neither how long the merchant is known nor whether it was
            // verified, so the customer is warned as for a new one.
            verified: false,
            age_days: 0,
            currency: Currency::parse(&need("currency")?).map_err(|_| Down)?,
            fixed,
            single_use: fixed.is_some(),
            tips: false,
        })))
    }
}

impl Payments for Peers {
    async fn quote<O: Declared>(
        &self,
        _: &Admitted<O>,
        key: [u8; 16],
        ask: &QuoteAsk,
    ) -> Result<Quoted, Halted> {
        self.offer(key, ask, None, None).await.map_err(halted)
    }

    async fn standing(&self, quote_id: &str) -> Answered<Standing> {
        match self.net.standing(Look::Quote(quote_id)).await {
            Ok(Some(found)) => {
                let said = news(&found);
                Ok(Standing {
                    movement: Some((found.movement, said)),
                    may_follow: false,
                })
            }
            Ok(None) => Ok(Standing {
                movement: None,
                may_follow: false,
            }),
            Err(_) => Err(Down),
        }
    }
}

impl Mandates for Peers {
    async fn put_mandate<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        terms: &AutoTerms,
    ) -> Result<Mandated, Halted> {
        let session = admitted.evidence().session();
        let party = session.ok_or(GeneralError::NotAuthenticated)?.party();
        let party = party.to_string();
        let given = confirmation().ok_or(GeneralError::ApprovalRequired)?;
        let key = admitted.key().ok_or(GeneralError::NotAllowed)?;
        let id = minted("mnd", &["auto_pay", &party, key.as_str()]).map_err(halted)?;
        let body = MandateBody {
            mandate: &id,
            party: &party,
            acting_for: None,
            destination: ("biller", &terms.biller_id),
            program: None,
            most: terms.most,
            // A bill comes when it comes; the largest amount is what bounds it.
            rhythm: "ANY",
            executions: None,
            last_day: None,
            confirmation: given,
            replaces: terms.replaces.as_deref(),
        };
        let step = step(&["put_mandate", key.as_str()]).map_err(halted)?;
        let kept = self.net.put_mandate(&step, body).await;
        let kept = kept.map_err(|fault| unsettled(fault, &id))?;
        Ok(Mandated {
            mandate_id: kept.id,
            party_id: kept.party,
            owner: kept.owner,
            terms: terms.clone(),
        })
    }

    async fn put_program<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        terms: &ProgramTerms,
    ) -> Result<(String, String), Halted> {
        let session = admitted.evidence().session();
        let party = session.ok_or(GeneralError::NotAuthenticated)?.party();
        let party = party.to_string();
        let given = confirmation().ok_or(GeneralError::ApprovalRequired)?;
        let key = admitted.key().ok_or(GeneralError::NotAllowed)?;
        let (id, last) = (terms.mandate_id.to_string(), terms.last_day.to_string());
        let shops: Vec<String> = terms.merchants.iter().map(ToString::to_string).collect();
        let period = terms.period.to_uppercase();
        let mut program = json!({
            "name": terms.name.write(), "publicKey": terms.public_key.as_str(),
            "period": format!("MOVEMENT_RHYTHM_{period}"),
            "periodMost": terms.period_most.write(), "shops": shops,
        });
        if let (Some(above), Some(fields)) = (terms.ask_above, program.as_object_mut()) {
            fields.insert("askAbove".to_owned(), above.write());
        }
        let body = MandateBody {
            mandate: &id,
            party: &party,
            acting_for: None,
            destination: ("merchant", ""),
            program: Some(program),
            most: terms.most,
            rhythm: "ANY",
            executions: None,
            last_day: Some(&last),
            confirmation: given,
            replaces: None,
        };
        let step = step(&["put_program", key.as_str()]).map_err(halted)?;
        let kept = self.net.put_mandate(&step, body).await;
        let kept = kept.map_err(|fault| unsettled(fault, &id))?;
        Ok((kept.party, kept.owner))
    }

    // `movement` has no reading of a mandate.

    async fn mandate_active(&self, mandate_id: &str) -> Answered<bool> {
        let found = self.net.mandate(mandate_id).await.map_err(down)?;
        Ok(found.is_some_and(|mandate| mandate.active))
    }

    async fn end_mandate(&self, mandate_id: &str) -> Answered<()> {
        let key = step(&["end_mandate", mandate_id]).map_err(down)?;
        self.net.end_mandate(&key, mandate_id).await.map_err(down)
    }

    async fn quote_run(&self, key: [u8; 16], ask: &RunAsk) -> Result<Quoted, RunRefusal> {
        let mandate = Some((ask.mandate_id.as_str(), ask.execution));
        let order = ask.order.as_ref().map(|order| {
            json!({"orderId": order.order_id.as_str(), "until": order.until.to_string(),
                "signature": order.signature.as_str()})
        });
        let found = self.offer(key, &ask.quote, mandate, order.as_ref()).await;
        found.map_err(|fault| match fault {
            fault if fault.is(NO_MONEY) => RunRefusal::Unfunded,
            fault if fault.is(STOPPED) => RunRefusal::Stopped,
            NotDone::Refused(_) => RunRefusal::Refused,
            NotDone::NotSent | NotDone::Unknown(_) => RunRefusal::NoAnswer,
        })
    }

    async fn submit_run(&self, key: [u8; 16], ask: &RunAsk, quote_id: &str) -> RunSent {
        let proof = json!({"mandate": {"mandateId": ask.mandate_id, "execution": ask.execution}});
        let Ok(key) = keyed(key) else {
            return RunSent::Unknown;
        };
        match self.net.submit(&key, quote_id, proof).await {
            Ok(found) if found.ended() != Some(false) => RunSent::Taken,
            Err(fault) if fault.is(NO_MONEY) => RunSent::Unfunded,
            Err(fault) if fault.is(STOPPED) => RunSent::Stopped,
            Ok(_) | Err(NotDone::Refused(_)) => RunSent::Refused,
            Err(NotDone::NotSent | NotDone::Unknown(_)) => RunSent::Unknown,
        }
    }
}

impl Debits for Peers {
    absent! { Err(Down) =>
        holder(&str) -> Answered<Option<String>>;
        give_back([u8; 16], &str, Money) -> Answered<String>;
        refuse_at_network(&str, &str, [u8; 16]) -> Answered<()>;
    }
    absent! { DebitSent::Unknown => execute_debit([u8; 16], &DebitOrder) -> DebitSent; }

    async fn put_debit_mandate<O: Declared>(
        &self,
        _: &Admitted<O>,
        _: &DebitTerms,
    ) -> Result<DebitMandated, Halted> {
        core::future::ready(Err(GeneralError::FeatureDisabled.into())).await
    }

    async fn available(&self, party: &str, currency: &str) -> Answered<i64> {
        let filter = json!({"partyId": party, "currency": currency,
            "kind": "WALLET_KIND_CUSTOMER"});
        let wallets = self.net.wallets(filter).await.map_err(down)?;
        let main = wallets.iter().find(|wallet| wallet.main && wallet.gives);
        let main = main.ok_or(Down)?;
        let (_, available) = self.net.balance(&main.id).await.map_err(down)?;
        Ok(available.minor_units())
    }
}

impl Parties for Peers {
    async fn source_currency(
        &self,
        party: &str,
        source: &PaymentSource,
    ) -> Answered<Option<Currency>> {
        let PaymentSource::WalletId(id) = source else {
            // Linked accounts are known to `accounts`, which this module never calls.
            return Err(Down);
        };
        let found = self.net.wallet(&id.to_string()).await.map_err(down)?;
        let own = found.filter(|wallet| wallet.party.as_deref() == Some(party));
        Ok(own.map(|wallet| wallet.currency))
    }

    async fn active(&self, party: &str) -> Answered<bool> {
        let found = self.net.masked(party).await.map_err(down)?;
        Ok(found.is_some_and(|party| party.active()))
    }

    // No purpose of this module reads a phone number (parties §15).

    /// `parties` tells who holds a number, so that no list of numbers leaves it.
    async fn own_number(&self, party: &str, number: &str) -> Answered<bool> {
        let found = self.net.by_phone(number, "payee_confirmation").await;
        Ok(found.map_err(down)?.iter().any(|holder| holder == party))
    }

    async fn put_reference(&self, party: &str, value: &str, key: [u8; 16]) -> Answered<String> {
        let outside = Outside {
            kind: "BILLER_REFERENCE".to_owned(),
            institution: None,
            number: Some(value.to_owned()),
            country: None,
        };
        self.net
            .put_outside(key, party, &outside)
            .await
            .map_err(down)
    }

    async fn reference(&self, reference: &str) -> Answered<Option<String>> {
        let found = self.net.outside(reference).await.map_err(down)?;
        Ok(found.and_then(|(_, outside)| outside.number))
    }

    async fn put_note(&self, party: &str, content: &str, key: [u8; 16]) -> Answered<String> {
        let kind = Text::TransferNote;
        self.net
            .put_note(key, party, kind, content)
            .await
            .map_err(down)
    }

    async fn notes(&self, references: &[&str]) -> Answered<Vec<Option<String>>> {
        self.net.notes(references).await.map_err(down)
    }
}

impl Messages for Peers {
    // `message.Send` takes a number only for a code: a token to another number has no way yet.

    async fn send_token(
        &self,
        party: &str,
        purchase_id: &str,
        token: &str,
        key: [u8; 16],
    ) -> Answered<()> {
        let values = Filled::default()
            .text("token", token)
            .text("reference", purchase_id);
        self.told("token_ready", party, key, values).await
    }

    async fn debit_news(
        &self,
        party: &str,
        news: DebitNews,
        payee_name_ref: &str,
        amount: Money,
        day: &str,
        key: [u8; 16],
    ) -> Answered<()> {
        let payee = self.net.note(payee_name_ref).await.map_err(down)?;
        let (_, payee) = payee.ok_or(Down)?;
        let template = match news {
            DebitNews::Confirm => "debit_confirm",
            DebitNews::Coming => "debit_coming",
            DebitNews::Missing => "debit_missing",
            DebitNews::Executed => "debit_executed",
            DebitNews::Refused => "debit_refused",
        };
        let values = Filled::default()
            .text("payee", &payee)
            .money("money", amount)
            .date("date", CalendarDate::parse(day).map_err(|_| Down)?);
        self.told(template, party, key, values).await
    }

    async fn payment_result(
        &self,
        party: &str,
        purchase_id: &str,
        paid: bool,
        key: [u8; 16],
    ) -> Answered<()> {
        let template = if paid {
            "payment_done"
        } else {
            "payment_failed"
        };
        let values = Filled::default().text("reference", purchase_id);
        self.told(template, party, key, values).await
    }

    async fn token_late(&self, party: &str, purchase_id: &str, key: [u8; 16]) -> Answered<()> {
        let values = Filled::default().text("reference", purchase_id);
        self.told("token_late", party, key, values).await
    }
}

impl Peers {
    async fn told(
        &self,
        template: &str,
        party: &str,
        key: [u8; 16],
        values: Filled,
    ) -> Answered<()> {
        let party = PartyId::parse(party).map_err(|_| Down)?;
        let key = keyed(key).map_err(down)?;
        let told = self.net.tell(template, party, &key, values);
        told.await.map_err(down)
    }
}

impl Settings for Peers {
    fn rules(&self) -> Rules {
        let (today, minute) = self.house.now(SystemClock.now());
        Rules {
            today: today.to_string(),
            minute_of_day: minute.into(),
            ..self.rules.clone()
        }
    }

    absent! { Err(Down) =>
        own_debit_max(&str) -> Answered<Option<i64>>;
    }

    async fn own_billers(&self) -> Answered<Vec<ImportedBiller>> {
        core::future::ready(Ok(self.billers.clone())).await
    }

    async fn notice_until(
        &self,
        today: CalendarDate,
        business_days: u16,
    ) -> Answered<CalendarDate> {
        let found = self.house.later(today, business_days).ok_or(Down);
        core::future::ready(found).await
    }
}

impl Staff for Peers {
    async fn alert(&self, code: &'static str) {
        self.alerts.raise(code);
        core::future::ready(()).await;
    }
}

/// How much one step of a job takes on.
const PAGE: u16 = 100;

pub(crate) async fn serve(
    mut common: Common,
    database: Database,
    around: Around,
    keys: &ModuleKeys,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    common.delivers::<payments::PaymentEvent>(&database, &around.alerts)?;
    let jobs = common.jobs(Module::Payments, &database, &around.alerts, &random);
    common
        .check(
            payments::Storage,
            &database,
            random.as_ref(),
            payments::QUERIES,
        )
        .await?;
    let register = include_str!("../../../../registers/settings/payments.json");
    let keys = keys.clone();
    let random_of = random.clone();
    let module = around.live_released(register, move |around, chosen, release| {
        let house = House::of(&around.own, release)?;
        let billers = rulings::billers(release.all())?;
        let mut rules = rules(chosen, &house)?;
        let languages = rulings::languages(release.all());
        if !languages.is_empty() {
            rules.languages = languages;
        }
        // Without a biller anywhere there is no catalogue to import, and nothing to warn of.
        let sells = !billers.is_empty() || around.net.connector(Kind::Biller).is_some();
        let peers = Arc::new(Peers {
            billers,
            outdoors: Outdoors::default(),
            rules,
            net: around.net.clone(),
            house,
            alerts: around.alerts.clone(),
        });
        let clock = Arc::new(SystemClock);
        let module = PaymentModule::new(clock, random_of.clone(), peers, &keys.mark, &keys.seal);
        Ok((Arc::new(module), sells))
    })?;
    let module = Arc::new(module);
    let inbox = crate::news::to_payments(module.clone());
    common.receives(Module::Payments, &database, inbox);
    let work = kit_program::jobs!(jobs, module;
        refresh_catalogue => |ctx| {
            let held = module.now();
            if held.1 {
                done(held.0.refresh_catalogue(&mut ctx).await)
            } else {
                Some(Step::Idle)
            }
        };
        run_auto_pays => |ctx| done(module.now().0.run_auto_pays(&mut ctx, PAGE).await);
        run_debits => |ctx| done(module.now().0.run_debits(&mut ctx, PAGE).await);
        notice_bills => |ctx| done(Box::pin(module.now().0.notice_bills(&mut ctx, PAGE)).await);
        remind => |ctx| done(Box::pin(module.now().0.remind(&mut ctx, PAGE)).await);
        measure_billers => |ctx| done(module.now().0.measure_billers(&mut ctx).await);
        run_programs => |ctx| done(Box::pin(module.now().0.run_programs(&mut ctx, PAGE)).await);
        end_mandates => |ctx| done(module.now().0.end_mandates(&mut ctx, PAGE).await);
        collect_payments => |ctx| done(module.now().0.collect_payments(&mut ctx, PAGE).await);
        settle_purchases => |ctx| done(module.now().0.settle_purchases(&mut ctx, PAGE).await);
    );
    let offer = Offer {
        database,
        module: payments::Storage,
        service: "wallet.v1.PaymentService",
        operations: payments::OPERATIONS,
        door: move |host: PerCall<payments::Storage>| {
            let held = module.now().0.clone();
            let shared = Beside(
                closure::DbDoor(held.clone(), host.clone()),
                wallet_use::DbDoor(held.clone(), host.clone()),
            );
            Beside(payments::DbDoor(held, host), shared)
        },
    };
    let shared = &[closure::OPERATIONS, wallet_use::OPERATIONS];
    Box::pin(common.serve_sharing(offer, shared, random, work)).await
}

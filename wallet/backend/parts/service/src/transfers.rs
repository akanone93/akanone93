// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `transfers` and what it asks of `movement`, `parties`, `wallets` and the payment
//! network.

use core::future::Future;
use std::sync::Arc;

use kit_contract::Beside;
use kit_contract::shared::{closure, wallet_use};
use kit_contract::{Admitted, Halted, Module, Names, Refused, Value, Wire as _};
use kit_db::Database;
use kit_errors::GeneralError;
use kit_ids::{Clock as _, Random, SystemClock};
use kit_jobs::Step;
use kit_money::Currency;
use kit_program::ask::{NotDone, confirmation};
use kit_program::config::ConfigFault;
use kit_program::ground::PerCall;
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use serde_json::json;
use transfers::{
    AbroadReceiver, Acting, Answered, Bank, BankAccount, Calendar, CancelOutcome, Checked,
    CodeTarget, Corridor, Credited, Down, Endpoint, LinkedAccount, LocalNow, MandateStanding,
    MandateTerms, Mandated, Mandates, Network, Outlets, Parties, PartyData, Payments, Person,
    QuoteAsk, Quoted, RemitReport, Remittances, Reported, ReturnCredit, Rules, RunAsk, RunQuote,
    Seat, ServeAsk, Settings, Standing, TransferFindable, TransferFrequency, TransferModule,
    TransferQuote, Wallet, Wallets, Wish, op,
};

use crate::around::Around;
use crate::banks::{self, Banks, Timetable};
use crate::net::{
    self, Alike, Kind, Look, MandateBody, NO_MONEY, Net, Outside, QuoteBody, Text, halted, keyed,
    minted, step, text, unsettled,
};
use standing::absent;
use standing::{Chosen, House};

/// Everything around `transfers`.
struct Peers {
    net: Arc<Net>,
    house: House,
    rules: Rules,
    party_data: Vec<PartyData>,
    times: Timetable,
    banks: Banks,
    /// Whether the pack names a register of reported accounts.
    register: bool,
}

fn rules(chosen: &Chosen) -> Result<Rules, StartFault> {
    let minute = |all: Vec<u32>| all.first().copied().unwrap_or(0);
    let mut retries = [None; 5];
    let times = chosen.minutes("transfer.scheduleRetryTimes")?;
    for (slot, time) in retries.iter_mut().zip(times) {
        *slot = Some(time);
    }
    Ok(Rules {
        check_max_age: chosen.span("transfer.checkMaxAge")?,
        check_timeout: chosen.span("transfer.checkTimeout")?,
        stop_on_timeout: chosen.word("transfer.checkOnTimeout")? != "continue_with_warning",
        lookups_per_hour: chosen.count_at("transfer.lookupLimit", 0)?,
        lookups_per_day: chosen.count_at("transfer.lookupLimit", 1)?,
        // Which other ways the institution offers is a list of `configuration`.
        ways: Names::NONE,
        findable_default: match chosen.word("transfer.findableDefault")? {
            "everyone" => TransferFindable::Everyone,
            "known" => TransferFindable::Known,
            _ => TransferFindable::Nobody,
        },
        run_minute: minute(chosen.minutes("transfer.scheduleRunTime")?),
        retry_minutes: retries,
        pause_after: chosen.count("transfer.schedulePauseAfter")?,
        preview_count: chosen.count("transfer.previewCount")?,
        run_lease: core::time::Duration::from_secs(300),
        request_lifetime: chosen.span("transfer.requestLifetime")?,
        requests_per_day: chosen.count("transfer.requestsPerDay")?,
        requests_per_receiver: chosen.count("transfer.requestsPerReceiver")?,
        recall_window: chosen.span("transfer.recallWindow")?,
        recall_answer_time: chosen.span("transfer.recallAnswerTime")?,
        claim_lifetime: chosen.span("transfer.claimLifetime")?,
        return_at_original_rate: chosen.word("transfer.remitReturnRate")? == "original",
    })
}

/// The rules of the law on the data of payer and payee. One that cannot be read stops the
/// module: without it a payment would leave that must not.
fn party_data(chosen: &Chosen) -> Result<Vec<PartyData>, StartFault> {
    let rules = chosen.law_words("transfers.partyData");
    let stated = rules.iter().filter(|text| *text != "none");
    let read = |text: &String| {
        PartyData::parse(text)
            .ok_or_else(|| ConfigFault::Invalid("transfers.partyData", "a list of rules").into())
    };
    stated.map(read).collect()
}

fn down(_: NotDone) -> Down {
    Down
}

/// The word of the engine for a side that this module names in its own words.
fn side(end: &Endpoint) -> Result<net::End<'_>, NotDone> {
    let kind = match end.kind.as_str() {
        "wallet" => "wallet",
        "account" => "linked_account",
        "bank_account" | "abroad" => "external_account",
        "phone" => "alias",
        _ => return Err(NotDone::NotSent),
    };
    Ok((kind, &end.reference))
}

fn wallet_of(found: net::Wallet) -> Option<Wallet> {
    Some(Wallet {
        wallet_id: found.id,
        owner: found.party?,
        number: found.number,
        currency: found.currency,
        may_receive: found.takes,
    })
}

const fn rhythm(frequency: TransferFrequency) -> &'static str {
    match frequency {
        TransferFrequency::Once => "ONCE",
        TransferFrequency::Daily => "DAILY",
        TransferFrequency::Weekly => "WEEKLY",
        TransferFrequency::Monthly => "MONTHLY",
        TransferFrequency::Yearly => "YEARLY",
    }
}

/// The offer of the engine in the words of this module.
fn quoted(ask: &QuoteAsk, found: &net::Quoted) -> Option<Quoted> {
    let quote = TransferQuote::accept(found.in_words("version")?).ok()?;
    Some(Quoted {
        source: ask.source.clone(),
        destination: ask.destination.clone(),
        quote,
    })
}

fn standing(found: net::Standing) -> Standing {
    match found.ended() {
        Some(true) => Standing::Completed(found.movement),
        None => Standing::Open(found.movement),
        Some(false) if found.reason.as_deref() == Some("INSUFFICIENT_FUNDS") => Standing::Unfunded,
        Some(false) => Standing::Refused,
    }
}

impl Peers {
    async fn quote_for(&self, key: [u8; 16], ask: &QuoteAsk) -> Result<Quoted, Halted> {
        let work = async {
            let body = QuoteBody {
                order: None,
                movement_type: &ask.movement_type,
                source: side(&ask.source)?,
                destination: side(&ask.destination)?,
                amount: ask.amount,
                reference: ask.network_reference.as_deref(),
                mandate: None,
                parent: None,
                own: ask.own,
                service_step: false,
                counter: ask.counter.as_ref().map(seated),
                counter_receiver: None,
            };
            let found = self.net.quote(&keyed(key)?, &body).await?;
            quoted(ask, &found).ok_or_else(net::unread)
        };
        work.await.map_err(halted)
    }

    /// One mandate per request: the same request gives the same identifier.
    async fn mandate_for<O: kit_contract::Declared>(
        &self,
        admitted: &Admitted<O>,
        terms: &MandateTerms,
        replaces: Option<&str>,
    ) -> Result<Mandated, Halted> {
        let session = admitted.evidence().session();
        let party = session.ok_or(GeneralError::NotAuthenticated)?.party();
        let party = party.to_string();
        let given = confirmation().ok_or(GeneralError::ApprovalRequired)?;
        let key = admitted.key().ok_or(GeneralError::NotAllowed)?;
        let id = minted("mnd", &["mandate", &party, key.as_str()]).map_err(halted)?;
        let body = MandateBody {
            mandate: &id,
            party: &party,
            acting_for: None,
            destination: side(&terms.destination).map_err(halted)?,
            program: None,
            most: terms.most,
            rhythm: rhythm(terms.rhythm),
            executions: terms.executions,
            last_day: terms.last_day.as_deref(),
            confirmation: given,
            replaces,
        };
        let step = step(&["put_mandate", key.as_str()]).map_err(halted)?;
        let kept = self.net.put_mandate(&step, body).await;
        let kept = kept.map_err(|fault| unsettled(fault, &id))?;
        Ok(Mandated {
            mandate_id: kept.id,
            party_id: kept.party,
            owner: kept.owner,
            active: kept.active,
            terms: terms.clone(),
        })
    }

    fn person_of(&self, found: net::Masked, wallets: Vec<net::Wallet>) -> Option<Person> {
        let mut own = wallets
            .into_iter()
            .filter(|wallet| wallet.kind == "CUSTOMER");
        let main = own.find(|wallet| wallet.main && wallet.currency == self.house.currency);
        Some(Person {
            party_id: found.id,
            name: found.name?,
            // No purpose of this module reads a phone number (parties §15).
            phones: Vec::new(),
            wallet: main.and_then(wallet_of),
        })
    }
}

impl Acting for Peers {
    async fn may_act(&self, wish: &Wish<'_>) -> Answered<Result<(), Refused>> {
        // Which accounts a user of a company may use, and up to what amount, is known to
        // `business` alone, and `transfers` may not ask it. Without these limits the right
        // of the relation is too much, so nobody acts for a company here.
        if !wish.rights.is_empty() {
            return Err(down(NotDone::NotSent));
        }
        let held = self.net.right(wish.person, wish.whom, wish.relation).await;
        if held.map_err(down)? {
            return Ok(Ok(()));
        }
        Ok(Err(kit_errors::Failure::from(GeneralError::NotFound).into()))
    }
}

impl Parties for Peers {
    async fn by_phone(&self, phone: &str) -> Answered<Option<Person>> {
        let found = self.net.by_phone(phone, "payee_confirmation").await;
        match found.map_err(down)?.as_slice() {
            [] => Ok(None),
            [one] => {
                let person = self.person(one).await?;
                Ok(person.map(|person| Person {
                    phones: vec![phone.to_owned()],
                    ..person
                }))
            }
            // Two owners of one number say that nobody knows whose it is.
            _ => Err(Down),
        }
    }

    async fn person(&self, party: &str) -> Answered<Option<Person>> {
        let Some(found) = self.net.masked(party).await.map_err(down)? else {
            return Ok(None);
        };
        if !found.active() {
            return Ok(None);
        }
        let filter = json!({"partyId": party});
        let wallets = self.net.wallets(filter).await.map_err(down)?;
        self.person_of(found, wallets).map(Some).ok_or(Down)
    }

    /// The name that the customer typed is the right one where both are the same.
    async fn compare_name(&self, party: &str, name: &str) -> Answered<Checked> {
        let found = self.net.compare_name(party, name).await.map_err(down)?;
        Ok(match found {
            Alike::Same => Checked::Match(None),
            Alike::Nearly(right) => Checked::CloseMatch(right),
            Alike::Other => Checked::NoMatch(None),
        })
    }

    async fn put_external_account(
        &self,
        owner: &str,
        account: &BankAccount,
        key: [u8; 16],
    ) -> Answered<String> {
        let outside = Outside {
            kind: "BANK_ACCOUNT".to_owned(),
            institution: Some(account.bank_code.clone()),
            number: Some(account.number.clone()),
            country: None,
        };
        self.net
            .put_outside(key, owner, &outside)
            .await
            .map_err(down)
    }

    async fn put_phone(&self, owner: &str, phone: &str, key: [u8; 16]) -> Answered<String> {
        let outside = Outside {
            kind: "ALIAS".to_owned(),
            institution: None,
            number: Some(phone.to_owned()),
            country: None,
        };
        self.net
            .put_outside(key, owner, &outside)
            .await
            .map_err(down)
    }

    async fn external_account(&self, reference: &str) -> Answered<Option<BankAccount>> {
        let found = self.net.outside(reference).await.map_err(down)?;
        Ok(found.and_then(|(_, account)| {
            Some(BankAccount {
                bank_code: account.institution?,
                number: account.number?,
            })
        }))
    }

    async fn put_note(&self, owner: &str, content: &str, key: [u8; 16]) -> Answered<String> {
        let kind = Text::TransferNote;
        self.net
            .put_note(key, owner, kind, content)
            .await
            .map_err(down)
    }

    async fn notes(&self, references: &[&str]) -> Answered<Vec<Option<String>>> {
        self.net.notes(references).await.map_err(down)
    }
}

impl Wallets for Peers {
    async fn by_number(&self, number: &str) -> Answered<Option<Wallet>> {
        let found = self.net.wallets(json!({"number": number})).await;
        Ok(found.map_err(down)?.into_iter().next().and_then(wallet_of))
    }

    absent! { Err(Down) =>
        linked_account(&str, &str) -> Answered<Option<LinkedAccount>>;
    }

    async fn by_id(&self, wallet: &str) -> Answered<Option<Wallet>> {
        let found = self.net.wallet(wallet).await.map_err(down)?;
        Ok(found.and_then(wallet_of))
    }
}

/// What a check of a payee says.
fn checked(content: &Value) -> Checked {
    let name = text(content, "registered_name");
    match text(content, "result").as_deref() {
        Some("match") => Checked::Match(name),
        Some("close_match") => match text(content, "suggested_name").or(name) {
            Some(name) => Checked::CloseMatch(name),
            None => Checked::NoMatch(None),
        },
        Some("no_match") => Checked::NoMatch(name),
        Some("not_possible") => Checked::NotOffered,
        _ => Checked::NoAnswer,
    }
}

/// What the register says. A refusal and a word that nobody knows are no answer.
fn reported(content: Option<&Value>) -> Option<Reported> {
    match text(content?, "state")?.as_str() {
        "none" => Some(Reported::NoEntry),
        "suspected" => Some(Reported::Suspected),
        "confirmed" => Some(Reported::Confirmed),
        _ => None,
    }
}

impl Network for Peers {
    absent! { Err(Down) =>
        request_return(&str, &str, &str) -> Answered<bool>;
    }

    // No document names the institution as a receive code does, so none is known to be its own.
    absent! { Ok(None) => read_code(&str) -> Answered<Option<CodeTarget>>; }

    async fn bank(&self, code: &str) -> Answered<Option<Bank>> {
        let around = (&self.times, &self.house);
        let now = SystemClock.now();
        self.banks
            .bank(&self.net, around, code, now)
            .await
            .map_err(down)
    }

    fn account_fits(&self, account: &BankAccount) -> impl Future<Output = Answered<bool>> + Send {
        core::future::ready(Ok(banks::fits(account)))
    }

    async fn reported(&self, account: &BankAccount) -> Answered<Reported> {
        if !self.register {
            return Ok(Reported::NoRegister);
        }
        let content = json!({"institution": account.bank_code, "number": account.number});
        let found = self
            .net
            .enquire(Kind::Registry, "LookUpReported", "enquiry", &content);
        reported(found.await.map_err(down)?.as_ref()).ok_or(Down)
    }

    async fn resolve_alias(&self, phone: &str) -> Answered<Option<BankAccount>> {
        let content = json!({"alias_kind": "phone", "alias": phone});
        let kind = Kind::PaymentNetwork;
        let found = self
            .net
            .enquire(kind, "ResolveAlias", "name_check", &content);
        let Some(found) = found.await.map_err(down)? else {
            return Ok(None);
        };
        let account = found.get("account").ok_or(Down)?;
        Ok(Some(BankAccount {
            bank_code: text(account, "participant").ok_or(Down)?,
            number: text(account, "number").ok_or(Down)?,
        }))
    }

    async fn check_payee(&self, account: &BankAccount, name: Option<&str>) -> Answered<Checked> {
        let mut content = json!({"account": {"kind": "bank_account",
            "participant": account.bank_code, "number": account.number},
            "name_kind": "person"});
        if let (Some(name), Some(fields)) = (name, content.as_object_mut()) {
            fields.insert("name".to_owned(), json!({ "full": name }));
        }
        let kind = Kind::PaymentNetwork;
        let found = self.net.enquire(kind, "CheckPayee", "name_check", &content);
        // The other bank that does not check at all has refused.
        let found = found.await.map_err(down)?;
        Ok(found.map_or(Checked::NotOffered, |found| checked(&found)))
    }
}

impl Payments for Peers {
    absent! { Err(Down) =>
        credit_return(&ReturnCredit) -> Answered<Option<Credited>>;
    }

    async fn quote(
        &self,
        _: &Admitted<op::Prepare>,
        key: [u8; 16],
        ask: &QuoteAsk,
    ) -> Result<Quoted, Halted> {
        self.quote_for(key, ask).await
    }

    async fn quote_answer(
        &self,
        _: &Admitted<op::AnswerRequest>,
        key: [u8; 16],
        ask: &QuoteAsk,
    ) -> Result<Quoted, Halted> {
        self.quote_for(key, ask).await
    }

    async fn quote_return(
        &self,
        _: &Admitted<op::AnswerRecall>,
        key: [u8; 16],
        ask: &QuoteAsk,
    ) -> Result<Quoted, Halted> {
        self.quote_for(key, ask).await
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

impl Outlets for Peers {
    async fn serve(&self, key: [u8; 16], ask: &ServeAsk) -> Result<Seat, Halted> {
        let body = net::ServeBody {
            counter: ask.counter.write(),
            service: "CLAIM_TRANSFER",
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

impl Mandates for Peers {
    async fn put_mandate(
        &self,
        admitted: &Admitted<op::CreateSchedule>,
        terms: &MandateTerms,
    ) -> Result<Mandated, Halted> {
        self.mandate_for(admitted, terms, None).await
    }

    async fn replace_mandate(
        &self,
        admitted: &Admitted<op::ChangeSchedule>,
        terms: &MandateTerms,
        former: &str,
    ) -> Result<Mandated, Halted> {
        self.mandate_for(admitted, terms, Some(former)).await
    }

    // `movement` has no reading of a mandate; a waiting one is learned from `PutMandate`.

    /// A mandate that the engine does not know is none that could be used.
    async fn mandate(&self, mandate: &str) -> Answered<MandateStanding> {
        let found = self.net.mandate(mandate).await.map_err(down)?;
        Ok(match found {
            Some(found) if found.active => MandateStanding::Active,
            Some(found) if !found.ended => MandateStanding::Waiting,
            _ => MandateStanding::Ended,
        })
    }

    async fn end_mandate(&self, mandate: &str) -> Answered<()> {
        let key = step(&["end_mandate", mandate]).map_err(down)?;
        self.net.end_mandate(&key, mandate).await.map_err(down)
    }

    async fn quote_run(
        &self,
        key: [u8; 16],
        ask: &RunAsk,
    ) -> Result<RunQuote, Result<Standing, Halted>> {
        let work = async {
            let body = QuoteBody {
                order: None,
                movement_type: &ask.movement_type,
                source: side(&ask.source)?,
                destination: side(&ask.destination)?,
                amount: ask.amount,
                reference: None,
                mandate: Some((&ask.mandate_id, ask.execution)),
                parent: None,
                own: false,
                service_step: false,
                counter: None,
                counter_receiver: None,
            };
            let found = self.net.quote(&keyed(key)?, &body).await?;
            found.id().ok_or_else(net::unread)
        };
        match work.await {
            Ok(quote_id) => Ok(RunQuote {
                quote_id,
                ask: ask.clone(),
            }),
            Err(fault) if fault.is(NO_MONEY) => Err(Ok(Standing::Unfunded)),
            Err(fault) => Err(Err(halted(fault))),
        }
    }

    async fn submit_run(
        &self,
        key: [u8; 16],
        ask: &RunAsk,
        quote: &str,
    ) -> Result<Standing, Halted> {
        let proof = json!({"mandate": {"mandateId": ask.mandate_id, "execution": ask.execution}});
        let key = keyed(key).map_err(halted)?;
        match self.net.submit(&key, quote, proof).await {
            Ok(found) => Ok(standing(found)),
            Err(fault) if fault.is(NO_MONEY) => Ok(Standing::Unfunded),
            Err(fault) => Err(unsettled(fault, quote)),
        }
    }

    async fn run_standing(&self, quote: &str) -> Answered<Option<Standing>> {
        let found = self.net.standing(Look::Quote(quote)).await.map_err(down)?;
        Ok(found.map(standing))
    }
}

impl Settings for Peers {
    fn rules(&self) -> Rules {
        self.rules
    }

    fn party_data(&self) -> (Currency, Vec<PartyData>) {
        (self.house.currency, self.party_data.clone())
    }
}

/// The days around a date that count for a schedule.
const NEAR: i32 = 31;

impl Calendar for Peers {
    fn local_now(&self) -> LocalNow {
        let (date, minute) = self.house.now(SystemClock.now());
        LocalNow {
            date: date.to_string(),
            minute: minute.into(),
        }
    }

    fn closed_days(&self, near: &[&str]) -> Vec<String> {
        let dates = near
            .iter()
            .filter_map(|day| kit_ids::CalendarDate::parse(day).ok());
        let around = dates.flat_map(|day| (-NEAR..=NEAR).filter_map(move |n| day.plus_days(n)));
        let mut closed: Vec<_> = around.filter(|day| !self.house.business(*day)).collect();
        closed.sort_unstable();
        closed.dedup();
        closed.iter().map(ToString::to_string).collect()
    }
}

impl Remittances for Peers {
    absent! { Err(Down) =>
        corridors() -> Answered<Vec<Corridor>>;
        sender_lacks(&str, &[&str]) -> Answered<Vec<String>>;
        keep_receiver(&str, &AbroadReceiver, [u8; 16]) -> Answered<String>;
        remittance(&str) -> Answered<Option<RemitReport>>;
        cancel_remittance(&str) -> Answered<CancelOutcome>;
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
    common.delivers::<transfers::TransferEvent>(&database, &around.alerts)?;
    let jobs = common.jobs(Module::Transfers, &database, &around.alerts, &random);
    common
        .check(
            transfers::Storage,
            &database,
            random.as_ref(),
            transfers::QUERIES,
        )
        .await?;
    let register = include_str!("../../../../registers/settings/transfers.json");
    let keys = keys.clone();
    let random_of = random.clone();
    let module = around.live(register, move |around, chosen, house| {
        let peers = Arc::new(Peers {
            net: around.net.clone(),
            house,
            rules: rules(chosen)?,
            party_data: party_data(chosen)?,
            times: Timetable::of(chosen)
                .ok_or(ConfigFault::Invalid("networks", "times and days"))?,
            banks: Banks::default(),
            register: registers(chosen),
        });
        let module =
            TransferModule::new(Arc::new(SystemClock), random_of.clone(), peers, &keys.mark);
        Ok(module)
    })?;
    let inbox = crate::news::to_transfers(module.clone());
    common.receives(Module::Transfers, &database, inbox);
    let work = kit_program::jobs!(jobs, module;
        run_schedules => |ctx| done(module.now().run_schedules(&mut ctx, PAGE).await);
        expire_requests => |ctx| done(module.now().expire_requests(&mut ctx, PAGE).await);
        lapse_recalls => |ctx| done(module.now().lapse_recalls(&mut ctx, PAGE).await);
        credit_returns => |ctx| {
            let mut after = String::new();
            loop {
                match module.now().credit_returns(&mut ctx, &after, PAGE).await.ok()? {
                    Some(last) => after = last,
                    None => break Some(Step::Idle),
                }
            }
        };
        send_network_recalls => |ctx| {
            let mut after = None;
            loop {
                let asked = module.now();
                let sent = asked.send_network_recalls(&mut ctx, after.as_deref(), PAGE).await;
                after = sent.ok()?;
                if after.is_none() {
                    break Some(Step::Idle);
                }
            }
        };
    );
    let offer = Offer {
        database,
        module: transfers::Storage,
        service: "wallet.v1.TransferService",
        operations: transfers::OPERATIONS,
        door: move |host: PerCall<transfers::Storage>| {
            let held = module.now();
            let shared = Beside(
                closure::DbDoor(held.clone(), host.clone()),
                wallet_use::DbDoor(held.clone(), host.clone()),
            );
            Beside(transfers::DbDoor(held, host), shared)
        },
    };
    let shared = &[closure::OPERATIONS, wallet_use::OPERATIONS];
    Box::pin(common.serve_sharing(offer, shared, random, work)).await
}

/// Whether the country keeps a register of reported accounts.
fn registers(chosen: &Chosen) -> bool {
    let named = chosen.law_words("networks.fraudRegister");
    named.iter().any(|name| name != "none")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test may stop at a broken pack")]

    use super::*;

    // Verifies: TRF-084, CFG-113 (U).
    #[test]
    fn a_register_is_asked_only_where_the_country_names_one() {
        let base = include_str!("../../../../countries/xb/pack.json");
        let own = include_str!("../../../../countries/xu/pack.json");
        let register = include_str!("../../../../registers/settings/transfers.json");
        for (named, asked) in [("none", false), ("reported_accounts", true)] {
            let pack = Chosen::pack_with(own, &[("networks.fraudRegister", json!(named))]);
            let chosen = Chosen::of_pack(register, &pack.unwrap(), Some(base));
            assert_eq!(registers(&chosen.unwrap()), asked, "{named}");
        }
    }

    // Verifies: TRF-084 (C).
    #[test]
    fn only_a_clear_word_of_the_register_counts() {
        let said = |state: &str| reported(Some(&json!({"state": state})));
        assert_eq!(said("none"), Some(Reported::NoEntry));
        assert_eq!(said("suspected"), Some(Reported::Suspected));
        assert_eq!(said("confirmed"), Some(Reported::Confirmed));
        for unknown in [None, said("clean"), said(""), reported(Some(&json!({})))] {
            assert_eq!(unknown, None);
        }
        assert_eq!(reported(None), None);
    }
}

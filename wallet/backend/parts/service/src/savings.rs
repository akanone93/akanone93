// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `savings` and what it asks of `parties`, `wallets` and `movement`. Its products
//! are documents of `configuration`; without one it opens no deposit.

use core::future::Future;
use std::sync::Arc;

use jiff::civil::Date;
use kit_contract::Beside;
use kit_contract::Module;
use kit_contract::shared::{closure, wallet_use};
use kit_db::Database;
use kit_ids::{
    CalendarDate, Clock as _, MandateId, Masked, PartyId, PrivateTextId, QuoteId, Random,
    SavingsGroupId, SavingsId, SystemClock, WalletId, mask_name,
};
use kit_money::{Currency, Money};
use kit_program::alerts::Alerts;
use kit_program::ask::NotDone;
use kit_program::config::ConfigFault;
use kit_program::ground::PerCall;
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use savings::{
    Answer, Cancellation, ClaimFacts, ClaimSent, Cover, GroupSettings, Holding, HoldingTransaction,
    InsuranceProduct, Mandate, MoveKind, Moved, Offer as Insured, Outside, ProductTerms,
    ProviderState, SavingsModule, Settings, Transfer, Unanswered, WalletFacts, WalletRole,
};
use serde_json::json;

use crate::around::Around;
use crate::investments;
use crate::net::{Look, Net, Opening, QuoteBody, step};
use standing::absent;
use standing::{Chosen, House};

/// Everything around `savings`.
struct Peers {
    net: Arc<Net>,
    house: House,
    alerts: Alerts,
    settings: Settings,
}

const HOUR: u64 = 3_600;
const DAY: u64 = 86_400;

/// `savings.rateNotice`: what the country demands before a change for customers; an institution
/// can only give more time.
fn notice_days(chosen: &Chosen) -> u32 {
    let Some(law) = chosen.law_number("notices.customerChangeDays") else {
        return u32::MAX;
    };
    let own = chosen.span("savings.rateNotice").ok();
    let own = own.and_then(|own| u32::try_from(own.as_secs().div_euclid(DAY)).ok());
    own.map_or(law, |own| own.max(law))
}

fn settings(
    chosen: &Chosen,
    currency: Currency,
    terms: Vec<ProductTerms>,
) -> Result<Settings, StartFault> {
    let whole = |key, unit: u64| {
        let span = chosen.span(key)?.as_secs().div_euclid(unit);
        Ok::<_, StartFault>(u32::try_from(span).unwrap_or(u32::MAX))
    };
    Ok(Settings {
        max_goals: chosen.count("savings.maxGoals")?,
        rule_failure_limit: chosen.count("savings.ruleFailureLimit")?,
        exit_delay_hours: whole("savings.emergencyExitDelay", HOUR)?,
        forecast_window_days: whole("savings.forecastWindow", DAY)?,
        connected: match chosen.word("savings.mode")? {
            "native" => false,
            "connected" => true,
            _ => {
                let form = "`native` or `connected`";
                return Err(ConfigFault::Invalid("savings.mode", form).into());
            }
        },
        cooling_off_days: chosen.law_number("products.coolingOffDays").unwrap_or(0),
        // Without a word of the country no rate of a deposit changes.
        rate_notice_days: notice_days(chosen),
        holding_max_age_days: whole("savings.holdingMaxAge", DAY)?,
        arranger_code: String::new(),
        complaint_code: String::new(),
        claim_enquiry_hours: whole("savings.claimEnquiryInterval", HOUR)?,
        groups: GroupSettings {
            max_members: chosen.count("savings.groupMaxMembers")?,
            forming_days: whole("savings.groupFormingLifetime", DAY)?,
            invitation_days: whole("savings.invitationLifetime", DAY)?,
            approval_hours: whole("savings.payoutApprovalLifetime", HOUR)?,
            officer_waiting_days: whole("savings.newOfficerWaiting", DAY)?,
            // Without an amount no group takes money.
            balance_max: chosen
                .minor_at("savings.groupBalanceMax", 0, currency.decimals())
                .unwrap_or(0),
        },
        terms,
    })
}

fn down(_: NotDone) -> Unanswered {
    Unanswered
}

const fn kind(kind: MoveKind) -> Option<&'static str> {
    Some(match kind {
        MoveKind::Contribution => "savings_contribution",
        MoveKind::Withdrawal => "savings_withdrawal",
        MoveKind::DepositOpen => "deposit_open",
        MoveKind::DepositClose => "deposit_close",
        MoveKind::GroupContribution => "group_contribution",
        MoveKind::GroupPayout => "group_payout",
        MoveKind::Interest | MoveKind::PartnerPayment | MoveKind::PartnerPayout => return None,
    })
}

impl Peers {
    async fn open(&self, product: &str, opening: Opening<'_>) -> Answer<WalletId> {
        let key = step(&["open_wallet", product]).map_err(down)?;
        let made = self.net.open_wallet(&key, &opening).await.map_err(down)?;
        WalletId::parse(&made.id).map_err(|_| Unanswered)
    }
}

impl Outside for Peers {
    fn settings(&self) -> Settings {
        self.settings.clone()
    }

    fn today(&self) -> Date {
        let (today, _) = self.house.now(SystemClock.now());
        // Both write a day the same way.
        today.to_string().parse().unwrap_or(Date::MIN)
    }

    fn business_day(&self, date: Date) -> bool {
        let day = CalendarDate::parse(&date.to_string());
        day.is_ok_and(|day| self.house.business(day))
    }

    async fn wallet(&self, id: WalletId) -> Answer<Option<WalletFacts>> {
        let id = id.to_string();
        let Some(found) = self.net.wallet(&id).await.map_err(down)? else {
            return Ok(None);
        };
        let Some(owner) = found.party.and_then(|party| PartyId::parse(&party).ok()) else {
            return Ok(None);
        };
        let (booked, available) = self.net.balance(&id).await.map_err(down)?;
        Ok(Some(WalletFacts {
            owner,
            role: match found.kind.as_str() {
                "CUSTOMER" => WalletRole::Own,
                "POT" => WalletRole::Pot,
                _ => WalletRole::Other,
            },
            currency: found.currency,
            booked,
            available,
            can_receive: found.takes,
        }))
    }

    async fn closing_balance(&self, wallet: WalletId, date: Date) -> Answer<Money> {
        let (wallet, date) = (wallet.to_string(), date.to_string());
        self.net.closing(&wallet, &date).await.map_err(down)
    }

    // A reservation and a payment on the word of this module alone are refused by the engine.
    absent! { Err(Unanswered) =>
        reserve(&Transfer) -> Answer<bool>;
        release(&str) -> Answer<()>;
        submit(&Transfer) -> Answer<Moved>;
        put_mandate(&Mandate) -> Answer<bool>;
        provider_open(SavingsId, Money) -> Answer<ProviderState>;
        provider_get(SavingsId) -> Answer<ProviderState>;
        provider_close(SavingsId, Money, &str) -> Answer<ProviderState>;
        certificate(SavingsId, PartyId, &str) -> Answer<[u8; 16]>;
        owns_document(PartyId, &str) -> Answer<bool>;
        insurance_products() -> Answer<Vec<InsuranceProduct>>;
        insurance_quote(&str, &str, PartyId, Option<PrivateTextId>) -> Answer<Option<Insured>>;
        insurance_buy(SavingsId, &str, PartyId) -> Answer<Cover>;
        insurance_get(SavingsId) -> Answer<Cover>;
        insurance_premium(SavingsId, Date, Money, &str) -> Answer<Cover>;
        insurance_cancel(SavingsId, Date) -> Answer<Cancellation>;
        insurance_file(&ClaimSent) -> Answer<()>;
        insurance_add(&ClaimSent) -> Answer<()>;
        insurance_claim(&str) -> Answer<ClaimFacts>;
        private_pages(PartyId) -> Answer<bool>;
        ussd_pin(PartyId, kit_ids::ApprovalId, &str) -> Answer<bool>;
    }

    async fn holdings(&self, party: PartyId) -> Answer<Vec<Holding>> {
        let found = investments::holdings(&self.net, &self.house, &party.to_string()).await;
        found.map_err(down)
    }

    async fn holding_transactions(&self, party: PartyId) -> Answer<Vec<HoldingTransaction>> {
        let (today, party) = (self.today(), party.to_string());
        let found = investments::transactions(&self.net, today, &party).await;
        found.map_err(down)
    }

    async fn tell_staff(&self, _: SavingsId) -> Answer<()> {
        self.alerts.raise("savings.depositNotPaid");
        core::future::ready(Ok(())).await
    }

    async fn open_pot(
        &self,
        goal: SavingsId,
        owner: PartyId,
        currency: Currency,
    ) -> Answer<WalletId> {
        let (goal, owner) = (goal.to_string(), owner.to_string());
        let found = self.net.masked(&owner).await.map_err(down)?;
        let level = format!("level{}", found.ok_or(Unanswered)?.level);
        let opening = Opening {
            kind: "POT",
            purpose: "GOAL",
            currency: currency.code(),
            owner: &owner,
            party: Some(&owner),
            owner_kind: "person",
            level: &level,
            evidence: core::slice::from_ref(&goal),
        };
        self.open(&goal, opening).await
    }

    async fn close_pot(&self, pot: WalletId) -> Answer<bool> {
        let pot = pot.to_string();
        let closed = self.net.end_wallet(&pot, "goal_closed");
        closed.await.map_err(down)
    }

    async fn may_act(&self, actor: PartyId, holder: PartyId) -> Answer<bool> {
        let (actor, holder) = (actor.to_string(), holder.to_string());
        self.net.guardian(&actor, &holder).await.map_err(down)
    }

    async fn quote(&self, transfer: &Transfer) -> Answer<Option<QuoteId>> {
        let (Some(from), Some(to), Some(kind)) = (transfer.from, transfer.to, kind(transfer.kind))
        else {
            return Err(Unanswered);
        };
        // An offer of the engine has no place for interest or for the approvals of a group.
        let plain = transfer.interest.minor_units() == 0 && transfer.tax.minor_units() == 0;
        if !plain {
            return Err(Unanswered);
        }
        let (from, to) = (from.to_string(), to.to_string());
        let body = QuoteBody {
            order: None,
            movement_type: kind,
            source: ("wallet", &from),
            destination: ("wallet", &to),
            amount: transfer.amount,
            reference: None,
            mandate: None,
            parent: None,
            own: matches!(transfer.kind, MoveKind::Withdrawal | MoveKind::DepositClose),
            service_step: false,
            counter: None,
            counter_receiver: None,
        };
        let key = step(&["quote", &transfer.key]).map_err(down)?;
        match self.net.quote(&key, &body).await {
            Ok(found) => {
                let id = found.id().ok_or(Unanswered)?;
                QuoteId::parse(&id).map(Some).map_err(|_| Unanswered)
            }
            Err(NotDone::Refused(_)) => Ok(None),
            Err(NotDone::NotSent | NotDone::Unknown(_)) => Err(Unanswered),
        }
    }

    async fn outcome(&self, key: &str) -> Answer<Option<Moved>> {
        let key = step(&["submit", key]).map_err(down)?;
        let found = self.net.standing(Look::Key(key.as_str())).await;
        let Some(found) = found.map_err(down)? else {
            return Ok(None);
        };
        match found.ended() {
            Some(true) => {
                let id = kit_ids::MovementId::parse(&found.movement);
                id.map(|id| Some(Moved::Done(id))).map_err(|_| Unanswered)
            }
            Some(false) => Ok(Some(Moved::Refused)),
            None => Err(Unanswered),
        }
    }

    async fn end_mandate(&self, id: [u8; 16]) -> Answer<()> {
        let mandate = MandateId::from_bytes(id).map_err(|_| Unanswered)?;
        let mandate = mandate.to_string();
        let key = step(&["end_mandate", &mandate]).map_err(down)?;
        self.net.end_mandate(&key, &mandate).await.map_err(down)
    }

    async fn may_take_part(&self, party: PartyId) -> Answer<bool> {
        let found = self.net.masked(&party.to_string()).await.map_err(down)?;
        Ok(found.is_some_and(|party| party.active() && party.level > 0))
    }

    async fn open_group_wallet(
        &self,
        group: SavingsGroupId,
        currency: Currency,
    ) -> Answer<WalletId> {
        let group = group.to_string();
        let opening = Opening {
            kind: "GROUP",
            purpose: "GROUP",
            currency: currency.code(),
            owner: &group,
            party: None,
            owner_kind: "group",
            level: "none",
            evidence: core::slice::from_ref(&group),
        };
        self.open(&group, opening).await
    }

    async fn masked_names(&self, parties: &[PartyId]) -> Answer<Vec<Option<Masked>>> {
        let mut names = Vec::with_capacity(parties.len());
        for party in parties {
            let found = self.net.masked(&party.to_string()).await.map_err(down)?;
            let name = found.and_then(|party| party.name);
            names.push(name.and_then(|name| mask_name(&name).ok()));
        }
        Ok(names)
    }

    async fn own_wallet(&self, party: PartyId, currency: Currency) -> Answer<Option<WalletId>> {
        let filter = json!({"partyId": party.to_string(), "currency": currency.code(),
            "kind": "WALLET_KIND_CUSTOMER"});
        let found = self.net.wallets(filter).await.map_err(down)?;
        let own = found.iter().find(|wallet| wallet.main && wallet.takes);
        let id = own.map(|wallet| WalletId::parse(&wallet.id)).transpose();
        id.map_err(|_| Unanswered)
    }

    async fn owns_text(&self, party: PartyId, text: PrivateTextId) -> Answer<bool> {
        let found = self.net.note(&text.to_string()).await.map_err(down)?;
        Ok(found.is_some_and(|(owner, _)| owner == party.to_string()))
    }
}

pub(crate) async fn serve(
    mut common: Common,
    database: Database,
    around: Around,
    _: &ModuleKeys,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    common.delivers::<savings::SavingsEvent>(&database, &around.alerts)?;
    let jobs = common.jobs(Module::Savings, &database, &around.alerts, &random);
    common
        .check(
            savings::Storage,
            &database,
            random.as_ref(),
            savings::QUERIES,
        )
        .await?;
    let register = include_str!("../../../../registers/settings/savings.json");
    let random_of = random.clone();
    let module = around.live_released(register, move |around, chosen, release| {
        let house = House::of(&around.own, release)?;
        let peers = Peers {
            settings: settings(
                chosen,
                house.currency,
                rulings::savings_terms(release.all())?,
            )?,
            net: around.net.clone(),
            house,
            alerts: around.alerts.clone(),
        };
        let module = SavingsModule::new(peers, Arc::new(SystemClock), random_of.clone());
        Ok(module)
    })?;
    let module = Arc::new(module);
    let inbox = crate::news::to_savings(module.clone(), around.net.clone());
    common.receives(Module::Savings, &database, inbox);
    let work = kit_program::jobs!(jobs, module;
        run_rules => |ctx| done(Box::pin(module.now().run_rules(&mut ctx)).await);
        run_deposits => |ctx| done(Box::pin(module.now().run_deposits(&mut ctx)).await);
        run_groups => |ctx| done(module.now().run_groups(&mut ctx).await);
        run_insurance => |ctx| done(module.now().run_insurance(&mut ctx).await);
    );
    let offer = Offer {
        database,
        module: savings::Storage,
        service: "wallet.v1.SavingsService",
        operations: savings::OPERATIONS,
        door: move |host: PerCall<savings::Storage>| {
            let held = module.now();
            let shared = Beside(
                closure::DbDoor(held.clone(), host.clone()),
                wallet_use::DbDoor(held.clone(), host.clone()),
            );
            Beside(savings::DbDoor(held, host), shared)
        },
    };
    let shared = &[closure::OPERATIONS, wallet_use::OPERATIONS];
    Box::pin(common.serve_sharing(offer, shared, random, work)).await
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    /// The delivered settings with these instead, in a country that has these values.
    fn chosen(register: &str, own: &[(&str, &str)], law: &[(&str, serde_json::Value)]) -> Chosen {
        let mut register: serde_json::Value = serde_json::from_str(register).unwrap();
        let rows = register
            .get_mut("settings")
            .unwrap()
            .as_array_mut()
            .unwrap();
        rows.retain(|row| {
            let keys = row.get("keys").unwrap().as_array().unwrap();
            !own.iter().any(|(key, _)| keys.contains(&(*key).into()))
        });
        for (key, text) in own {
            rows.push(serde_json::json!({"keys": [key], "default": text}));
        }
        let base = include_str!("../../../../countries/xb/pack.json");
        let pack = include_str!("../../../../countries/xu/pack.json");
        let pack = Chosen::pack_with(pack, law).unwrap();
        Chosen::of_pack(&register.to_string(), &pack, Some(base)).unwrap()
    }

    // Verifies: CFG-113, SAV-052.
    #[test]
    fn the_institution_gives_more_notice_than_the_country_and_never_less() {
        let register = include_str!("../../../../registers/settings/savings.json");
        let law = [("notices.customerChangeDays", serde_json::json!(45))];
        let days = |own: &str| notice_days(&chosen(register, &[("savings.rateNotice", own)], &law));
        assert_eq!(days("country value"), 45);
        assert_eq!(days("60 d"), 60);
        assert_eq!(days("7 d"), 45);
    }

    // Verifies: CFG-113.
    #[test]
    fn a_group_takes_money_only_up_to_an_amount_that_somebody_has_set() {
        let register = include_str!("../../../../registers/settings/savings.json");
        let read = |own: &[(&str, &str)]| {
            let home = Currency::parse("KWD").unwrap();
            settings(&chosen(register, own, &[]), home, Vec::new())
        };
        let usual = read(&[]).unwrap();
        assert_eq!((usual.connected, usual.groups.balance_max), (false, 0));
        let own = read(&[
            ("savings.mode", "`connected`"),
            ("savings.groupBalanceMax", "500 in the main unit"),
        ]);
        let own = own.unwrap();
        assert_eq!((own.connected, own.groups.balance_max), (true, 500_000));
        assert!(read(&[("savings.mode", "`both`")]).is_err());
    }
}

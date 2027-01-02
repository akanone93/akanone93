// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `business` and what it asks of `parties` and `wallets`. Orders, payment files and
//! direct debits need the operations of the engine for companies, which nobody serves yet.

use std::sync::Arc;

use aws_lc_rs::hmac;
use business::{
    Application, Authority, Billing, BusinessModule, BusinessNameCheck, BusinessRequirement,
    BusinessSignIn, Debits, Denied, Engine, Facts, FileSettings, FileWork, Incoming, Notice,
    Others, OutsideAccount, Parcel, Quoted, ReminderPlan, Secrets, Settings, Statement, Taken,
    TaxRule, Unavailable,
};
use kit_contract::Beside;
use kit_contract::shared::{closure, wallet_use};
use kit_contract::{EntityRef, KeptApproval, Masked, Module};
use kit_db::{Database, Tx, Work};
use kit_errors::GeneralError;
use kit_ids::{
    ApprovalId, CalendarDate, MovementId, PartyId, Random, RelationId, SystemClock, WalletId,
    mask_account,
};
use kit_money::{Currency, Money};
use kit_program::ask::NotDone;
use kit_program::config::ConfigFault;
use kit_program::ground::PerCall;
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use standing::Chosen;

use crate::around::Around;
use crate::net::{Applied, Filled, Net, Opening, step};
use standing::absent_boxed;

/// Everything around `business`.
struct Peers {
    net: Arc<Net>,
    currency: Currency,
    accounts: hmac::Key,
}

/// The settings in force.
fn settings(chosen: &Chosen) -> Result<Settings, ConfigFault> {
    let wrong = |key| ConfigFault::Invalid(key, "a value within its bounds");
    let days = chosen.numbers("business.reminderPlan")?.into_iter();
    let days: Vec<i32> = days.map(|day| i32::try_from(day).unwrap_or(0)).collect();
    let lines = chosen.count("business.maxFileLines")?;
    let reserve = chosen.count("business.debitReserve")?;
    let similar = chosen.span("business.similarPaymentDays")?.as_secs() / 86_400;
    Ok(Settings {
        files: FileSettings {
            max_lines: usize::try_from(lines).map_err(|_| wrong("business.maxFileLines"))?,
            max_size: chosen.bytes("business.maxFileSize")?,
            similar_days: u32::try_from(similar)
                .map_err(|_| wrong("business.similarPaymentDays"))?,
        },
        invite_lifetime: chosen.span("business.inviteLifetime")?,
        owner_change_delay: chosen.span("business.ownerChangeDelay")?,
        approval_lifetime: chosen.span("business.approvalLifetime")?,
        supplier_wait: chosen.span("business.supplierWait")?,
        reminder_after: chosen.span("business.reminderAfter")?,
        urgent_reminder_after: chosen.span("business.urgentReminderAfter")?,
        reminder_plan: ReminderPlan::new(&days).ok_or(wrong("business.reminderPlan"))?,
        delivery_retry: chosen.span("business.deliveryRetry")?,
        late_shift: chosen.span("business.lateShift")?,
        debit_reserve: u8::try_from(reserve).map_err(|_| wrong("business.debitReserve"))?,
        user_review_period: chosen.span("business.userReviewPeriod")?,
        user_review_grace: chosen.span("business.userReviewGrace")?,
        signature_skew: chosen.span("business.softwareClockSkew")?,
    })
}

fn down(_: NotDone) -> Unavailable {
    Unavailable
}

impl Peers {
    async fn held(&self, person: PartyId, organisation: PartyId, code: &str) -> Result<(), Denied> {
        let (person, organisation) = (person.to_string(), organisation.to_string());
        match self.net.right(&person, &organisation, code).await {
            Ok(true) => Ok(()),
            Ok(false) => {
                let refused = kit_errors::Failure::from(GeneralError::NotAllowed);
                Err(Denied::Refused(Box::new(refused.into())))
            }
            Err(_) => Err(Denied::Unavailable),
        }
    }
}

impl Engine for Peers {
    absent_boxed! { Err(Unavailable) =>
        submit(PartyId, PartyId, WalletId, &'a str, Money, &'a str)
            -> Work<'a, String, Unavailable>;
        quote(PartyId, PartyId, WalletId, &'a str, Money, &'a BusinessRequirement)
            -> Work<'a, Quoted, Unavailable>;
        facts(&'a str) -> Work<'a, Facts, Unavailable>;
        release(PartyId, &'a str, &'a [KeptApproval]) -> Work<'a, Taken, Unavailable>;
        cancel(PartyId, &'a str) -> Work<'a, (), Unavailable>;
        register_rule(&'a str, &'a str, &'a str, &'a [KeptApproval])
            -> Work<'a, Taken, Unavailable>;
        sign_ins(PartyId, PartyId) -> Work<'a, Vec<BusinessSignIn>, Unavailable>;
        obligations(PartyId, &'a [String]) -> Work<'a, Vec<EntityRef>, Unavailable>;
    }

    fn outside_account<'a>(
        &'a self,
        organisation: PartyId,
        external: &'a str,
    ) -> Work<'a, Option<OutsideAccount>, Unavailable> {
        Box::pin(async move {
            let found = self.net.outside(external).await.map_err(down)?;
            let Some((owner, account)) = found else {
                return Ok(None);
            };
            if owner != organisation.to_string() || account.kind != "BANK_ACCOUNT" {
                return Ok(None);
            }
            let institution = account.institution.ok_or(Unavailable)?;
            let number = account.number.ok_or(Unavailable)?;
            let whole = format!("{institution}\n{number}");
            let tag = hmac::sign(&self.accounts, whole.as_bytes());
            let masked = mask_account(&number).map_err(|_| Unavailable)?;
            Ok(Some(OutsideAccount {
                masked: Masked::parse(&masked.to_string()).map_err(|_| Unavailable)?,
                hash: tag.as_ref().try_into().map_err(|_| Unavailable)?,
                name_check: BusinessNameCheck::NotAvailable,
            }))
        })
    }
}

impl Others for Peers {
    // Sign-ins are not told to this module, and `parties` changes no rights
    // of a relation that stands.
    absent_boxed! { Err(Unavailable) =>
        sync_relation(RelationId, &'a [&'static str]) -> Work<'a, (), Unavailable>;
        end_sessions(PartyId, PartyId) -> Work<'a, (), Unavailable>;
    }
    absent_boxed! { Err(Denied::Unavailable) =>
        ussd_proof(PartyId, ApprovalId, &'a str) -> Work<'a, (), Denied>;
    }

    /// Only a completed application opens a company. `onboarding` holds no region of it.
    fn application<'a>(&'a self, application: &'a str) -> Work<'a, Application, Unavailable> {
        Box::pin(async move {
            let found = self.net.applied(application).await.map_err(down)?;
            let found = found.filter(Applied::completed).ok_or(Unavailable)?;
            Ok(Application {
                organisation: found.party.ok_or(Unavailable)?,
                owners: found.owners,
                region: None,
            })
        })
    }

    fn open_wallet<'a>(
        &'a self,
        organisation: PartyId,
        application: &'a str,
    ) -> Work<'a, WalletId, Unavailable> {
        Box::pin(async move {
            let organisation = organisation.to_string();
            let opening = Opening {
                kind: "COMPANY",
                purpose: "MAIN",
                currency: self.currency.code(),
                owner: &organisation,
                party: Some(&organisation),
                owner_kind: "organisation",
                level: "none",
                evidence: &[application.to_owned()],
            };
            let key = step(&["open_wallet", application]).map_err(down)?;
            let made = self.net.open_wallet(&key, &opening).await.map_err(down)?;
            WalletId::parse(&made.id).map_err(|_| Unavailable)
        })
    }

    fn add_relation<'a>(
        &'a self,
        person: PartyId,
        organisation: PartyId,
        codes: &'a [&'static str],
    ) -> Work<'a, RelationId, Unavailable> {
        Box::pin(async move {
            let (person, organisation) = (person.to_string(), organisation.to_string());
            let both = (person.as_str(), organisation.as_str());
            let made = self.net.hold("BUSINESS_USER_OF", both, codes).await;
            RelationId::parse(&made.map_err(down)?).map_err(|_| Unavailable)
        })
    }

    fn end_relation(&self, relation: RelationId) -> Work<'_, (), Unavailable> {
        Box::pin(async move {
            let ended = self.net.end_relation(&relation.to_string()).await;
            ended.map_err(down)
        })
    }

    fn verifies<'a>(
        &'a self,
        public_key: &'a str,
        text: &'a str,
        signature: &'a [u8],
    ) -> Work<'a, bool, Unavailable> {
        let signed = crate::signed::p256(public_key, text, signature);
        Box::pin(core::future::ready(Ok(signed)))
    }

    fn check_right(
        &self,
        person: PartyId,
        organisation: PartyId,
        code: &'static str,
    ) -> Work<'_, (), Denied> {
        Box::pin(self.held(person, organisation, code))
    }

    fn check_right_in<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        person: PartyId,
        organisation: PartyId,
        code: &'static str,
    ) -> Work<'t, (), Denied> {
        // The databases are apart, so the right is asked while the transaction is open: a
        // right that ended before is never used.
        Box::pin(self.held(person, organisation, code))
    }
}

impl Billing for Peers {
    absent_boxed! { Err(Unavailable) =>
        payment(MovementId) -> Work<'a, Incoming, Unavailable>;
        tax_rule(PartyId, &'static str) -> Work<'a, TaxRule, Unavailable>;
        register(PartyId, &'a str, &'a str) -> Work<'a, Authority, Unavailable>;
        hand_out(PartyId, &'a str, bool) -> Work<'a, (), Unavailable>;
        statement(WalletId, CalendarDate, CalendarDate) -> Work<'a, Statement, Unavailable>;
        pdf(&'a str) -> Work<'a, Vec<u8>, Unavailable>;
        planned(WalletId) -> Work<'a, Vec<(u16, i64)>, Unavailable>;
        target_allowed(PartyId, &'static str, &'a str) -> Work<'a, bool, Unavailable>;
        deliver(&'a Parcel<'a>) -> Work<'a, (), Unavailable>;
        tell_administrators(PartyId, &'a str) -> Work<'a, (), Unavailable>;
    }

    fn notify<'a>(&'a self, notice: &'a Notice) -> Work<'a, (), Unavailable> {
        Box::pin(async move {
            // A payer that is no party here is reached by no message.
            let payer = PartyId::parse(&notice.payer).map_err(|_| Unavailable)?;
            let template = match &*notice.kind {
                "reminder" => "invoice_reminder",
                "changed" => "invoice_changed",
                _ => return Err(Unavailable),
            };
            let company = self.net.masked(&notice.organisation).await.map_err(down)?;
            let company = company
                .and_then(|company| company.name)
                .ok_or(Unavailable)?;
            let values = Filled::default()
                .text("company", &company)
                .text("reference", &notice.reference)
                .money("money", notice.open);
            let key = step(&["notice", template, &notice.id]).map_err(down)?;
            let told = self.net.tell(template, payer, &key, values);
            told.await.map_err(down)
        })
    }

    fn owns<'a>(
        &'a self,
        organisation: PartyId,
        references: &'a [String],
    ) -> Work<'a, bool, Unavailable> {
        Box::pin(async move {
            let organisation = organisation.to_string();
            for reference in references {
                let owner = if reference.starts_with("xac_") {
                    let found = self.net.outside(reference).await.map_err(down)?;
                    found.map(|(owner, _)| owner)
                } else {
                    let found = self.net.note(reference).await.map_err(down)?;
                    found.map(|(owner, _)| owner)
                };
                if owner.as_deref() != Some(organisation.as_str()) {
                    return Ok(false);
                }
            }
            Ok(true)
        })
    }

    fn currency_of(&self, wallet: WalletId) -> Work<'_, Currency, Unavailable> {
        Box::pin(async move {
            let found = self.net.wallet(&wallet.to_string()).await.map_err(down)?;
            found.map(|wallet| wallet.currency).ok_or(Unavailable)
        })
    }

    fn balance(&self, wallet: WalletId) -> Work<'_, Money, Unavailable> {
        Box::pin(async move {
            let found = self.net.balance(&wallet.to_string()).await.map_err(down)?;
            Ok(found.1)
        })
    }
}

/// Every function of these stays with its refusal, which the module writes itself.
impl FileWork for Peers {}
impl Debits for Peers {}

pub(crate) async fn serve(
    mut common: Common,
    database: Database,
    around: Around,
    keys: &ModuleKeys,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    common.delivers::<business::BusinessEvent>(&database, &around.alerts)?;
    let jobs = common.jobs(Module::Business, &database, &around.alerts, &random);
    common
        .check(
            business::Storage,
            &database,
            random.as_ref(),
            business::QUERIES,
        )
        .await?;
    let register = include_str!("../../../../registers/settings/business.json");
    let keys = keys.clone();
    let random_of = random.clone();
    let module = around.live(register, move |around, chosen, house| {
        let peers = Arc::new(Peers {
            net: around.net.clone(),
            currency: house.currency,
            accounts: hmac::Key::new(hmac::HMAC_SHA256, &keys.mark),
        });
        let secrets = Secrets::new(&keys.mark, &keys.seal);
        let secrets = Arc::new(secrets.ok_or(ConfigFault::Invalid("keys", "a module key"))?);
        let clock = Arc::new(SystemClock);
        let module =
            BusinessModule::new(clock, random_of.clone(), settings(chosen)?, peers.clone())
                .map_err(|key| ConfigFault::Invalid(key, "a value within its bounds"))?
                .with_billing(peers.clone(), secrets.clone())
                .with_files(peers.clone(), secrets)
                .with_debits(peers);
        Ok(module)
    })?;
    let inbox = crate::news::to_business(module.clone());
    common.receives(Module::Business, &database, inbox);
    let work = kit_program::jobs!(jobs, module;
        run_due => |ctx| done(module.now().run_due(&mut ctx).await);
        run_orders => |ctx| done(module.now().run_orders(&mut ctx).await);
        run_suppliers => |ctx| done(module.now().run_suppliers(&mut ctx).await);
        run_mandates => |ctx| done(module.now().run_mandates(&mut ctx).await);
        run_debits => |ctx| done(module.now().run_debits(&mut ctx).await);
        remind_due => |ctx| done(module.now().remind_due(&mut ctx).await);
        register_due => |ctx| done(module.now().register_due(&mut ctx).await);
        warn_due => |ctx| done(module.now().warn_due(&mut ctx).await);
        make_exports => |ctx| done(module.now().make_exports(&mut ctx).await);
        deliver_due => |ctx| done(module.now().deliver_due(&mut ctx).await);
    );
    let offer = Offer {
        database,
        module: business::Storage,
        service: "wallet.v1.BusinessService",
        operations: business::OPERATIONS,
        door: move |host: PerCall<business::Storage>| {
            let held = module.now();
            let shared = Beside(
                closure::DbDoor(held.clone(), host.clone()),
                wallet_use::DbDoor(held.clone(), host.clone()),
            );
            Beside(business::DbDoor(held, host), shared)
        },
    };
    let shared = &[closure::OPERATIONS, wallet_use::OPERATIONS];
    Box::pin(common.serve_sharing(offer, shared, random, work)).await
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    const REGISTER: &str = include_str!("../../../../registers/settings/business.json");

    // Verifies: CFG-116 (U).
    #[test]
    fn the_program_reads_every_setting_of_companies() {
        let read = settings(&Chosen::delivered(REGISTER).unwrap()).unwrap();
        assert_eq!(read, Settings::default());
        read.check().unwrap();
        // Another value in force is another value of the module, never the delivered one.
        let changed = [
            (r#""24 h""#, r#""30 h""#),
            (r#""7 d""#, r#""9 d""#),
            (r#""4 h""#, r#""5 h""#),
            (r#""1 h""#, r#""2 h""#),
            (r#""48 h""#, r#""50 h""#),
            (r#""14 d""#, r#""15 d""#),
            (r#""365 d""#, r#""100 d""#),
            (r#""30 d""#, r#""31 d""#),
            (r#""10,000""#, r#""2,000""#),
            (r#""10 MB""#, r#""2 MB""#),
            (r#""10% of"#, r#""20% of"#),
            ("3, 10 and 20 days", "4, 5 and 6 days"),
        ];
        let mut register = REGISTER.to_owned();
        for (from, to) in changed {
            assert!(register.contains(from), "{from}");
            register = register.replace(from, to);
        }
        let read = settings(&Chosen::delivered(&register).unwrap()).unwrap();
        read.check().unwrap();
        let hours = |count: u64| std::time::Duration::from_secs(count * 3600);
        assert_eq!(read.approval_lifetime, hours(30));
        assert_eq!(read.owner_change_delay, hours(30));
        assert_eq!(read.supplier_wait, hours(30));
        assert_eq!(read.invite_lifetime, hours(9 * 24));
        assert_eq!(read.files.similar_days, 9);
        assert_eq!(read.files.max_lines, 2_000);
        assert_eq!(read.files.max_size, 2 * 1024 * 1024);
        assert_eq!(read.reminder_after, hours(5));
        assert_eq!(read.urgent_reminder_after, hours(2));
        assert_eq!(read.delivery_retry, hours(50));
        assert_eq!(read.late_shift, hours(15 * 24));
        assert_eq!(read.user_review_period, hours(100 * 24));
        assert_eq!(read.user_review_grace, hours(31 * 24));
        assert_eq!(read.debit_reserve, 20);
        assert_eq!(read.reminder_plan, ReminderPlan::new(&[4, 5, 6]).unwrap());
    }

    // Verifies: BUS-100, SCR-004.
    #[test]
    fn the_time_of_a_signed_call_may_be_off_by_a_minute_at_most() {
        let of = |text: &str| {
            let row = |skew: &str| {
                format!(
                    "\"default\": \"{skew}\",\n      \"keys\": [\n        \"business.softwareClockSkew\""
                )
            };
            assert!(REGISTER.contains(&row("60 s")));
            let register = REGISTER.replace(&row("60 s"), &row(text));
            settings(&Chosen::delivered(&register).unwrap()).unwrap()
        };
        let short = of("30 s");
        assert_eq!(short.signature_skew.as_secs(), 30);
        short.check().unwrap();
        let key = "business.softwareClockSkew";
        assert_eq!(of("5 min").check(), Err(key));
    }

    // Verifies: CFG-116 (U).
    #[test]
    fn a_plan_of_reminders_that_makes_no_sense_stops_the_program() {
        let plan = |days: &str| {
            let register = REGISTER.replace("3, 10 and 20 days after due date", days);
            settings(&Chosen::delivered(&register).unwrap())
        };
        assert_eq!(
            plan("none").unwrap().reminder_plan,
            ReminderPlan::new(&[]).unwrap()
        );
        assert!(plan("1, 2, 3, 4, 5").is_ok());
        for wrong in [
            "",
            "0",
            "5, 5",
            "9, 3",
            "1, 2, 3, 4, 5, 6",
            "sometimes",
            "3000000000",
        ] {
            assert!(plan(wrong).is_err(), "{wrong}");
        }
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `business` and what it asks of `parties` and `wallets`. Orders, payment files and
//! direct debits need the operations of the engine for companies, which nobody serves yet.

use std::sync::Arc;

use aws_lc_rs::hmac;
use business::{
    Application, Authority, Billing, BusinessModule, BusinessNameCheck, BusinessRequirement,
    BusinessSignIn, Debits, Denied, Engine, Facts, FileWork, Incoming, Notice, Others,
    OutsideAccount, Parcel, Quoted, Secrets, Settings, Statement, Taken, TaxRule, Unavailable,
};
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
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;

use crate::absent::absent_boxed;
use crate::around::Around;
use crate::net::{Net, Opening, step};

/// Everything around `business`.
struct Peers {
    net: Arc<Net>,
    currency: Currency,
    accounts: hmac::Key,
}

/// The settings of the document. `reminder_days` is fixed there for as long as the module
/// takes it as a list of the program itself.
fn settings() -> Settings {
    Settings::default()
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
    // Applications and sign-ins are not told to this module, and `parties` changes no rights
    // of a relation that stands.
    absent_boxed! { Err(Unavailable) =>
        application(&'a str) -> Work<'a, Application, Unavailable>;
        sync_relation(RelationId, &'a [&'static str]) -> Work<'a, (), Unavailable>;
        end_sessions(PartyId, PartyId) -> Work<'a, (), Unavailable>;
    }
    absent_boxed! { Err(Denied::Unavailable) =>
        ussd_proof(PartyId, ApprovalId, &'a str) -> Work<'a, (), Denied>;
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
        notify(&'a Notice) -> Work<'a, (), Unavailable>;
        statement(WalletId, CalendarDate, CalendarDate) -> Work<'a, Statement, Unavailable>;
        pdf(&'a str) -> Work<'a, Vec<u8>, Unavailable>;
        planned(WalletId) -> Work<'a, Vec<(u16, i64)>, Unavailable>;
        target_allowed(PartyId, &'static str, &'a str) -> Work<'a, bool, Unavailable>;
        deliver(&'a Parcel<'a>) -> Work<'a, (), Unavailable>;
        tell_administrators(PartyId, &'a str) -> Work<'a, (), Unavailable>;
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
    let module = around.live(register, move |around, _, house| {
        let peers = Arc::new(Peers {
            net: around.net.clone(),
            currency: house.currency,
            accounts: hmac::Key::new(hmac::HMAC_SHA256, &keys.mark),
        });
        let secrets = Secrets::new(&keys.mark, &keys.seal);
        let secrets = Arc::new(secrets.ok_or(ConfigFault::Invalid("keys", "a module key"))?);
        let clock = Arc::new(SystemClock);
        let module = BusinessModule::new(clock, random_of.clone(), settings(), peers.clone())
            .map_err(|key| ConfigFault::Invalid(key, "a value within its bounds"))?
            .with_billing(peers.clone(), secrets.clone())
            .with_files(peers.clone(), secrets)
            .with_debits(peers);
        Ok(module)
    })?;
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
        door: move |host| business::DbDoor(module.now(), host),
    };
    Box::pin(common.serve(offer, random, work)).await
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `messages`. No rules, no people and no provider are there yet: nothing is
//! known about anybody, and nothing is sent.

use std::sync::Arc;
use std::time::Duration;

use kit_contract::Module;
use kit_contract::{Language, PersonalText};
use kit_db::Database;
use kit_ids::{PartyId, Random, SystemClock};
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use messages::{
    Book, Keys, MessageChannel, MessageModule, People, Reach, Rule, Timing, Waiting, Words,
};

struct NoBook(Language);

impl Book for NoBook {
    fn rules(&self, _: &str) -> Vec<Rule> {
        Vec::new()
    }
    fn rule_of(&self, _: &str) -> Option<Rule> {
        None
    }
    fn release(&self) -> String {
        String::new()
    }
    fn all_rules(&self) -> Vec<Rule> {
        Vec::new()
    }
    fn institution(&self) -> String {
        String::new()
    }
    fn default_language(&self) -> Language {
        self.0.clone()
    }
    fn text(&self, _: &str, _: &str, _: MessageChannel, _: &Language) -> Option<String> {
        None
    }
    fn words(&self, _: &str, _: &Language) -> Option<Words> {
        None
    }
    // Every limit is zero: nothing may be sent.
    fn timing(&self) -> Timing {
        Timing {
            push_wait: Duration::ZERO,
            expiry_security: Duration::ZERO,
            expiry_money: Duration::ZERO,
            expiry_service: Duration::ZERO,
            expiry_offers: Duration::ZERO,
            resend_limit: 0,
            codes_short: 0,
            codes_day: 0,
            provider_timeout: Duration::ZERO,
            retry_pause: Duration::ZERO,
            tries: 0,
            max_sms_parts: 0,
            sms_part_cost: None,
            sms_budget: None,
            offers_per_day: 0,
            quiet: (0, 0),
            bulk_rate: 0,
            bulk_fail_percent: 0,
            email_code_tries: 0,
            email_code_lifetime: Duration::ZERO,
            push_failures: 0,
            retention: None,
        }
    }
}

struct Nobody;

impl People for Nobody {
    fn reach(&self, _: PartyId) -> Waiting<'_, Option<Reach>> {
        Box::pin(async { None })
    }
    fn name<'a>(&'a self, _: PartyId, _: &'a Language) -> Waiting<'a, Option<String>> {
        Box::pin(async { None })
    }
    fn staff_phone<'a>(&'a self, _: &'a PersonalText) -> Waiting<'a, Option<bool>> {
        Box::pin(async { None })
    }
}

pub(crate) async fn serve(
    mut common: Common,
    database: Database,
    keys: ModuleKeys,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    common
        .check(
            messages::Storage,
            &database,
            random.as_ref(),
            messages::QUERIES,
        )
        .await?;
    let keys =
        Keys::new(&keys.mark, &keys.seal).ok_or(StartFault::Keys("the keys of the module"))?;
    let language = Language::parse("en").map_err(|_| StartFault::Serve("the language"))?;
    let module = Arc::new(MessageModule::new(
        Arc::new(NoBook(language)),
        Arc::new(Nobody),
        keys,
        Vec::new(),
        Arc::new(SystemClock),
        random.clone(),
    ));
    let alerts = common.alerts(Module::Messages, &random)?;
    common.delivers::<messages::MessageEvent>(&database, &alerts)?;
    let offer = Offer {
        database,
        module: messages::Storage,
        service: "wallet.v1.MessageService",
        operations: messages::OPERATIONS,
        door: move |host| messages::DbDoor(module.clone(), host),
    };
    Box::pin(common.serve(offer, random, std::future::pending())).await
}

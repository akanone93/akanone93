// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `messages` with its limits and times. No rules, no people and no provider are
//! there yet: nothing is known about anybody, and nothing is sent.

use std::sync::Arc;
use std::time::Duration;

use kit_contract::Module;
use kit_contract::{Language, PersonalText};
use kit_db::Database;
use kit_ids::{PartyId, Random, SystemClock};
use kit_program::config::ConfigFault;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use messages::{
    Book, Keys, MessageChannel, MessageModule, People, Reach, Rule, Timing, Waiting, Words,
};
use standing::{Chosen, Live};

use crate::around::Around;

/// The limits as they are set, and no rule and no text.
struct NoBook {
    language: Language,
    told: Arc<Live<Timing>>,
}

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
        self.language.clone()
    }
    fn text(&self, _: &str, _: &str, _: MessageChannel, _: &Language) -> Option<String> {
        None
    }
    fn words(&self, _: &str, _: &Language) -> Option<Words> {
        None
    }
    fn timing(&self) -> Timing {
        *self.told.now()
    }
}

fn timing(chosen: &Chosen) -> Result<Timing, StartFault> {
    let expiry = |topic| chosen.span_of("message.expiry", topic);
    let (codes_short, codes_day) = chosen.both("message.codeLimit")?;
    let hours = chosen.minutes("message.quietHours")?;
    let minute = |at| {
        let found = hours.get(at).and_then(|minute| u16::try_from(*minute).ok());
        found.ok_or(ConfigFault::Invalid("message.quietHours", "from and to"))
    };
    Ok(Timing {
        push_wait: chosen.span("message.pushWait")?,
        expiry_security: expiry("security")?,
        expiry_money: expiry("money")?,
        expiry_service: expiry("service")?,
        expiry_offers: expiry("offers")?,
        resend_limit: chosen.count("message.resendLimit")?,
        codes_short,
        codes_day,
        // Of a provider; there is none.
        provider_timeout: Duration::ZERO,
        retry_pause: Duration::ZERO,
        tries: 0,
        max_sms_parts: chosen.count("message.maxSmsParts")?,
        // Without a price of a part nothing is counted against a budget.
        sms_part_cost: None,
        sms_budget: None,
        offers_per_day: chosen.count("message.offersPerDay")?,
        quiet: (minute(0)?, minute(1)?),
        bulk_rate: chosen.count("message.bulkRate")?,
        bulk_fail_percent: chosen.count("message.bulkFailShare")?,
        email_code_tries: chosen.count("message.emailCodeTries")?,
        email_code_lifetime: chosen.span("message.emailCodeLifetime")?,
        push_failures: chosen.count("message.pushFailures")?,
        retention: None,
    })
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
    around: Around,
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
    let register = include_str!("../../../../registers/settings/messages.json");
    let told = around.live(register, |_, chosen, _| timing(chosen))?;
    let module = Arc::new(MessageModule::new(
        Arc::new(NoBook { language, told }),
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

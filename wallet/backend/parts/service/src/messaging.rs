// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `messages` with the rules and texts of the release in force, and with its job.

use std::sync::Arc;
use std::time::Duration;

use kit_contract::{Language, Module};
use kit_db::Database;
use kit_ids::{Clock as _, Random, SystemClock};
use kit_jobs::Step;
use kit_program::config::ConfigFault;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use messages::{Keys, MessageModule, Timing};
use standing::{Chosen, House, Residency};
use tokio::sync::Mutex;

use crate::around::Around;
use crate::gateway::{Directory, gateways};
use crate::texts::{self, Texts};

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
        // The gate and the connector answer within 5 s (connector types §11).
        provider_timeout: Duration::from_secs(10),
        retry_pause: Duration::from_secs(2),
        tries: 3,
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
    let register = include_str!("../../../../registers/settings/messages.json");
    let folder = common.keys.clone();
    let told = around.live_released(register, move |around, chosen, release| {
        let house = House::of(&around.own, release)?;
        let language = Language::parse(&house.language);
        let language = language.map_err(|_| StartFault::Serve("the language"))?;
        let folders = (around.texts.as_deref(), &*folder);
        texts::told(release, folders, language, timing(chosen)?)
    })?;
    let told = Arc::new(told);
    let (own, standing) = (around.own.clone(), around.standing.clone());
    let offset = move || {
        let house = House::of(&own, &standing.release()).ok()?;
        let seconds = house.offset_seconds(SystemClock.now()).ok()?;
        i16::try_from(seconds.checked_div(60)?).ok()
    };
    let (own, standing) = (around.own.clone(), around.standing.clone());
    let day = move |at| Some(House::of(&own, &standing.release()).ok()?.now(at).0);
    let people = Directory {
        net: around.net.clone(),
        told: told.clone(),
        offset: Box::new(offset),
    };
    let module = Arc::new(MessageModule::new(
        Arc::new(Texts(told)),
        Arc::new(people),
        keys,
        gateways(&around.net),
        Arc::new(SystemClock),
        random.clone(),
    ));
    let alerts = common.alerts(Module::Messages, &random)?;
    common.delivers::<messages::MessageEvent>(&database, &alerts)?;
    let rules = around.live_released(register, |around, _, release| {
        Ok((House::of(&around.own, release)?, Residency::of(release)?))
    })?;
    let parts = Arc::new(crate::personal::Parts {
        net: around.net.clone(),
        stored: around.stored.clone(),
        rules: Arc::new(rules),
        alerts: alerts.clone(),
    });
    let inbox = crate::news::to_messages(module.clone(), Arc::new(day), parts);
    common.receives(Module::Messages, &database, inbox);
    let jobs = common.jobs(Module::Messages, &database, &alerts, &random);
    let held = Arc::new((module.clone(), Mutex::new(None)));
    let work = kit_program::jobs!(jobs, held;
        deliver => |ctx| match held.0.work(&mut ctx, &held.1).await {
            Ok(true) => Some(Step::Busy),
            Ok(false) => Some(Step::Idle),
            Err(_) => None,
        };
        remove_old => |ctx| match held.0.remove_old(&mut ctx).await {
            Ok(0) => Some(Step::Idle),
            Ok(_) => Some(Step::Busy),
            Err(_) => None,
        };
    );
    let offer = Offer {
        database,
        module: messages::Storage,
        service: "wallet.v1.MessageService",
        operations: messages::OPERATIONS,
        door: move |host| messages::DbDoor(module.clone(), host),
    };
    Box::pin(common.serve(offer, random, work)).await
}

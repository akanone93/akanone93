// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Whether an outside channel may be used for a person: what was chosen, consent, quiet hours,
//! offers of a day and the SMS budget. Asked when a message is made and again at hand-over.

use core::time::Duration;

use kit_db::{Context, RowId};
use kit_ids::PartyId;

use crate::fault::Fault;
use crate::ports::{Choice, Reach, Rule, Standing};
use crate::queries::Person;
use crate::{MessageChannel, MessageModule, MessageTopic};

/// What the module itself knows of a person for one topic.
pub(crate) struct Own {
    channels: Option<Vec<String>>,
    pub(crate) marketing_on: bool,
    pub(crate) detail: bool,
    pub(crate) email_confirmed: bool,
    /// The device and its sealed token.
    pub(crate) push: Option<(RowId, Vec<u8>)>,
    /// The SMS cost of this month.
    spent: i64,
}

impl Own {
    /// Whether the person wants this channel for this rule. A fixed rule and security are
    /// not switched off; where one channel must remain, a choice of none leaves all.
    pub(crate) fn wants(&self, rule: &Rule, channel: MessageChannel) -> bool {
        if rule.choice == Choice::Fixed || rule.topic == MessageTopic::Security {
            return true;
        }
        let Some(chosen) = &self.channels else {
            return true;
        };
        let has = |c: MessageChannel| chosen.iter().any(|word| word == c.code());
        let none = !rule.steps.iter().any(|step| has(step.channel));
        has(channel)
            || (channel == MessageChannel::Voice && has(MessageChannel::Sms))
            || (rule.choice == Choice::One && none)
    }

    /// What can reach the person by this rule.
    pub(crate) fn reach(&self, rule: &Rule, reach: &Reach) -> (bool, bool, bool) {
        let offers = rule.topic == MessageTopic::Offers && !self.marketing_on;
        let may = |channel| !offers && self.wants(rule, channel);
        (
            self.push.is_some() && may(MessageChannel::Push),
            reach.sms && may(MessageChannel::Sms),
            reach.email && self.email_confirmed && may(MessageChannel::Email),
        )
    }
}

/// The wait until quiet hours end, for the topics that keep them.
pub(crate) fn quiet_wait(
    topic: MessageTopic,
    reach: &Reach,
    setting: (u16, u16),
    now_millis: i64,
) -> Duration {
    if !matches!(topic, MessageTopic::Service | MessageTopic::Offers) {
        return Duration::ZERO;
    }
    let (from, to) = reach.quiet.unwrap_or(setting);
    let (from, to) = (i64::from(from), i64::from(to));
    let offset = i64::from(reach.utc_offset_minutes).saturating_mul(60);
    let second = now_millis
        .div_euclid(1000)
        .saturating_add(offset)
        .rem_euclid(86_400);
    let minute = second.div_euclid(60);
    let quiet = if from <= to {
        (from..to).contains(&minute)
    } else {
        minute >= from || minute < to
    };
    if !quiet {
        return Duration::ZERO;
    }
    let wait = to.saturating_mul(60).saturating_sub(second);
    Duration::from_secs(u64::try_from(wait.rem_euclid(86_400)).unwrap_or(0))
}

/// The local day of the person, as seconds since 1970 of the local clock.
pub(crate) fn local_seconds(reach: &Reach, now_millis: i64) -> i64 {
    let offset = i64::from(reach.utc_offset_minutes).saturating_mul(60);
    now_millis.div_euclid(1000).saturating_add(offset)
}

pub(crate) const fn standing(of: Standing) -> &'static str {
    match of {
        Standing::Active => "active",
        Standing::Closed => "closed",
        Standing::Deceased => "deceased",
        Standing::Erased => "erased",
    }
}

impl MessageModule {
    pub(crate) async fn own(
        &self,
        ctx: &mut Context,
        party: PartyId,
        topic: MessageTopic,
    ) -> Result<Own, Fault> {
        let id = RowId::new(party.to_bytes());
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(
                    async move { Ok::<_, Fault>(tx.optional::<Person>((id, topic.code())).await?) },
                )
            })
            .await?;
        let row = found.ok_or(Fault::Damaged("person"))?;
        let (channels, marketing_on, detail, email_confirmed, device, token, spent) = row;
        Ok(Own {
            channels,
            marketing_on,
            detail,
            email_confirmed,
            push: device.zip(token),
            spent,
        })
    }

    /// No further SMS of bulk or offers: the budget is used, or its use cannot be counted.
    pub(crate) fn budget_used(&self, own: &Own) -> bool {
        let timing = self.book.timing();
        timing.sms_budget.is_some_and(|budget| {
            timing.sms_part_cost.is_none() || own.spent >= budget.minor_units()
        })
    }

    /// The token of the push address, opened for one hand-over.
    pub(crate) fn token_of(&self, device: RowId, sealed: &[u8]) -> Result<String, Fault> {
        let plain = self.keys.open_bytes(device, sealed)?;
        String::from_utf8(plain).map_err(|_| Fault::Damaged("token"))
    }
}

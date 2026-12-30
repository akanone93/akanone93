// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Bulk messages as staff see and control them: prepared by one person, tried on one percent,
//! released by a second, and stopped at any time.

use kit_contract::{Admitted, Code, Token, UuidText};
use kit_db::{At, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{MessageId, StaffId};
use kit_money::{Currency, Money};

use crate::content;
use crate::fault::Fault;
use crate::queries::{
    CampaignApprove, CampaignControl, CampaignRow, CampaignTrial, Campaigns, InsertCampaign,
    Tallies, TallyRow,
};
use crate::texts::Order;
use crate::{
    ApproveCampaignRequest, MessageCampaign, MessageCampaignState, MessageChannel,
    MessageCriterion, MessageError, MessageModule, MessageTally, MessageTopic,
    PrepareCampaignRequest, op,
};

const fn invalid(field: &'static str) -> Fault {
    Fault::General(GeneralError::InvalidRequest { field })
}

fn uuid(row: &RowId) -> Result<UuidText, Fault> {
    let hex = content::hex(row.as_bytes());
    let part = |range| hex.get(range).unwrap_or_default();
    let text = format!(
        "{}-{}-{}-{}-{}",
        part(0..8),
        part(8..12),
        part(12..16),
        part(16..20),
        part(20..32)
    );
    UuidText::parse(&text).map_err(|_| Fault::Damaged("campaign id"))
}

/// The row of a campaign ID.
pub(crate) fn campaign_row(id: &UuidText) -> Result<RowId, Fault> {
    let hex: String = id.as_str().chars().filter(|c| *c != '-').collect();
    let value = u128::from_str_radix(&hex, 16).map_err(|_| invalid("campaign_id"))?;
    Ok(RowId::new(value.to_be_bytes()))
}

fn answered(word: Option<&(String,)>) -> Result<(), Fault> {
    match word.map(|(word,)| word.as_str()) {
        Some("done") => Ok(()),
        Some("missing") => Err(Fault::General(GeneralError::NotFound)),
        Some("own") => Err(Fault::General(GeneralError::NotAllowed)),
        Some("changed") => Err(Fault::General(GeneralError::ChangedMeanwhile)),
        _ => Err(MessageError::CampaignState.into()),
    }
}

fn version(etag: &Token) -> Result<i64, Fault> {
    etag.as_str().parse().map_err(|_| invalid("etag"))
}

fn count(value: i64) -> u64 {
    value.unsigned_abs()
}

fn campaign(row: &CampaignRow, tallies: &[TallyRow]) -> Result<MessageCampaign, Fault> {
    let (id, key, criteria, estimate, unit, currency, rate, start, state, by, approved, at) = row;
    let damaged = || Fault::Damaged("campaign");
    let criteria: Vec<(String, String)> = serde_json::from_str(criteria).map_err(|_| damaged())?;
    let criteria = criteria.iter().map(|(name, value)| {
        Ok::<_, Fault>(MessageCriterion {
            name: Code::parse(name).map_err(|_| damaged())?,
            value: Code::parse(value).map_err(|_| damaged())?,
        })
    });
    let currency = Currency::parse(currency).map_err(|_| damaged())?;
    let cost = Money::new(currency, *unit).checked_mul(*estimate);
    let mut total = [0_u64; 4];
    let mut trial = None;
    for (_, of_trial, sent, delivered, failed, skipped) in tallies.iter().filter(|t| t.0 == *id) {
        let these = [sent, delivered, failed, skipped].map(|n| count(*n));
        for (sum, value) in total.iter_mut().zip(these) {
            *sum = sum.saturating_add(value);
        }
        if *of_trial {
            let [sent, delivered, failed, skipped] = these;
            trial = Some(MessageTally {
                sent,
                delivered,
                failed,
                skipped,
            });
        }
    }
    let [sent, delivered, failed, skipped] = total;
    let staff = |text: &str| StaffId::parse(text).map_err(|_| damaged());
    Ok(MessageCampaign {
        id: uuid(id)?,
        template_key: Code::parse(key).map_err(|_| damaged())?,
        criteria: criteria.collect::<Result<_, _>>()?,
        estimate: count(*estimate),
        cost_estimate: cost.map_err(|_| damaged())?,
        rate: u32::try_from(*rate).map_err(|_| damaged())?,
        start_at: start.map(|At(at)| at),
        state: MessageCampaignState::of(state).ok_or_else(damaged)?,
        total: MessageTally {
            sent,
            delivered,
            failed,
            skipped,
        },
        trial,
        complaints: 0,
        created_by: staff(by)?,
        approved_by: approved.as_deref().map(staff).transpose()?,
        etag: Token::parse(&at.to_string()).map_err(|_| damaged())?,
    })
}

impl MessageModule {
    /// The text of a bulk message holds nothing of a person; its SMS parts give the cost.
    async fn bulk_parts(&self, key: &str, release: &str) -> Result<u32, Fault> {
        let rule = self
            .book
            .rule_of(key)
            .ok_or(MessageError::TemplateUnknown)?;
        // Only offers: they alone need consent, keep quiet hours and the number of a day.
        if rule.topic != MessageTopic::Offers || !rule.placeholders.is_empty() {
            return Err(invalid("template_key"));
        }
        let language = self.book.default_language();
        let mut parts = 0;
        for step in &rule.steps {
            let order = Order {
                rule: &rule,
                release,
                language: &language,
                channel: step.channel,
                values: &[],
                own: None,
                detail: false,
                code: None,
            };
            let text = self.compose(&order).await?;
            if step.channel == MessageChannel::Sms {
                parts = content::sms_parts(&text);
            }
        }
        Ok(parts)
    }

    pub(crate) async fn prepare_bulk(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PrepareCampaign>,
        request: &PrepareCampaignRequest,
    ) -> Result<MessageCampaign, Fault> {
        let staff = admitted.principal().staff_id();
        let staff = staff.ok_or(Fault::General(GeneralError::NotAllowed))?;
        if request.criteria.is_empty() || request.criteria.len() > 20 {
            return Err(invalid("criteria"));
        }
        let timing = self.book.timing();
        let rate = request.rate.unwrap_or(timing.bulk_rate);
        if rate == 0 || rate > timing.bulk_rate {
            return Err(invalid("rate"));
        }
        let release = self.book.release();
        let key = request.template_key.as_str();
        let parts = self.bulk_parts(key, &release).await?;
        // A cost that is not known is not shown as zero.
        let price = timing.sms_part_cost;
        let price = price.ok_or(Fault::General(GeneralError::FeatureDisabled))?;
        let unit = price.checked_mul(i64::from(parts));
        let unit = unit.map_err(|_| Fault::Damaged("cost"))?;
        let criteria: Vec<(&str, &str)> = request
            .criteria
            .iter()
            .map(|c| (c.name.as_str(), c.value.as_str()))
            .collect();
        let criteria = serde_json::to_string(&criteria).map_err(|_| Fault::Damaged("criteria"))?;
        let id = RowId::new(MessageId::new(&*self.clock, &*self.random).to_bytes());
        let (rate, staff) = (i32::try_from(rate).unwrap_or(1), staff.to_string());
        let params = (
            id,
            key,
            &*criteria,
            &*release,
            rate,
            request.start_at.map(At),
            unit.minor_units(),
            unit.currency().code(),
            &*staff,
        );
        tx.run::<InsertCampaign>(params).await?;
        self.shown_campaign(tx, id).await
    }

    async fn shown_campaign(&self, tx: &mut Tx<'_>, id: RowId) -> Result<MessageCampaign, Fault> {
        let top = crate::inbox::TOP;
        let rows = tx.all::<Campaigns>((Some(id), top, None, 1)).await?;
        let tallies = tx.all::<Tallies>((&[id][..],)).await?;
        let row = rows.first().ok_or(Fault::General(GeneralError::NotFound))?;
        campaign(row, &tallies)
    }

    pub(crate) async fn try_bulk(
        &self,
        tx: &mut Tx<'_>,
        id: &UuidText,
    ) -> Result<MessageCampaign, Fault> {
        let id = campaign_row(id)?;
        let done = tx.optional::<CampaignTrial>((id,)).await?;
        if done != Some((true,)) {
            return Err(MessageError::CampaignState.into());
        }
        self.shown_campaign(tx, id).await
    }

    pub(crate) async fn release_bulk(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ApproveCampaign>,
        request: &ApproveCampaignRequest,
    ) -> Result<MessageCampaign, Fault> {
        let not_allowed = || Fault::General(GeneralError::NotAllowed);
        let signed = admitted.evidence().signed().ok_or_else(not_allowed)?;
        let staff = signed.staff().to_string();
        let second = signed.second().ok_or_else(not_allowed)?.to_string();
        let id = campaign_row(&request.campaign_id)?;
        let seen = version(&request.etag)?;
        let params = (id, &*staff, &*second, seen);
        answered(tx.optional::<CampaignApprove>(params).await?.as_ref())?;
        self.shown_campaign(tx, id).await
    }

    pub(crate) async fn control_bulk(
        &self,
        tx: &mut Tx<'_>,
        id: &UuidText,
        to: MessageCampaignState,
        etag: Option<&Token>,
    ) -> Result<MessageCampaign, Fault> {
        let id = campaign_row(id)?;
        let seen = etag.map(version).transpose()?;
        let params = (id, to.code(), seen);
        answered(tx.optional::<CampaignControl>(params).await?.as_ref())?;
        self.shown_campaign(tx, id).await
    }

    /// One campaign, or a page of them.
    pub(crate) async fn campaigns(
        &self,
        ctx: &mut Context,
        one: Option<&UuidText>,
        state: Option<MessageCampaignState>,
        below: RowId,
        size: u32,
    ) -> Result<(Vec<MessageCampaign>, Option<RowId>), Fault> {
        let one = one.map(campaign_row).transpose()?;
        let state = state.map(MessageCampaignState::code);
        let limit = i64::from(size);
        let (rows, tallies) = ctx
            .read_boxed(|tx| {
                Box::pin(async move {
                    let rows = tx.all::<Campaigns>((one, below, state, limit)).await?;
                    let ids: Vec<RowId> = rows.iter().map(|row| row.0).collect();
                    let tallies = tx.all::<Tallies>((&ids[..],)).await?;
                    Ok::<_, Fault>((rows, tallies))
                })
            })
            .await?;
        let full = rows.len() == usize::try_from(size).unwrap_or(usize::MAX);
        let last = rows.last().map(|row| row.0).filter(|_| full);
        let all = rows.iter().map(|row| campaign(row, &tallies));
        Ok((all.collect::<Result<_, _>>()?, last))
    }
}

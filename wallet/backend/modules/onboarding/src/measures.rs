// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The measures of the journeys: counts and durations, without persons (`ONB-080`).

use kit_contract::{Admitted, Value};
use kit_db::Context;

use crate::app::code;
use crate::fault::Fault;
use crate::module::OnboardingModule;
use crate::ports::Ports;
use crate::queries::Measures;
use crate::{
    GetMeasuresRequest, GetMeasuresResponse, OnboardingChannel, OnboardingJourneyMeasure,
    OnboardingStepMeasure, OnboardingStopReason, op,
};

const DAMAGED: Fault = Fault::Damaged("measures");

fn count(of: &Value, name: &str) -> Result<u64, Fault> {
    of.get(name).and_then(Value::as_u64).ok_or(DAMAGED)
}

fn text<'a>(of: &'a Value, name: &str) -> Result<&'a str, Fault> {
    of.get(name).and_then(Value::as_str).ok_or(DAMAGED)
}

fn list<'a>(of: &'a Value, name: &str) -> Result<&'a Vec<Value>, Fault> {
    of.get(name).and_then(Value::as_array).ok_or(DAMAGED)
}

fn step(of: &Value) -> Result<OnboardingStepMeasure, Fault> {
    let median = of
        .get("seconds")
        .and_then(Value::as_i64)
        .map(|seconds| kit_contract::Duration::parse(&format!("{seconds} s")))
        .transpose()
        .map_err(|_| DAMAGED)?;
    Ok(OnboardingStepMeasure {
        step_code: code(text(of, "code")?)?,
        count: count(of, "count")?,
        median_duration: median,
    })
}

fn reason(of: &Value) -> Result<OnboardingStopReason, Fault> {
    Ok(OnboardingStopReason {
        reason_code: code(text(of, "code")?)?,
        count: count(of, "count")?,
    })
}

fn measure(json: &str) -> Result<OnboardingJourneyMeasure, Fault> {
    let v: Value = serde_json::from_str(json).map_err(|_| DAMAGED)?;
    Ok(OnboardingJourneyMeasure {
        journey_code: code(text(&v, "journeyCode")?)?,
        channel: OnboardingChannel::of(text(&v, "channel")?).ok_or(DAMAGED)?,
        started: count(&v, "started")?,
        completed: count(&v, "completed")?,
        refused: count(&v, "refused")?,
        abandoned: count(&v, "abandoned")?,
        expired: count(&v, "expired")?,
        steps: list(&v, "steps")?
            .iter()
            .map(step)
            .collect::<Result<_, _>>()?,
        stop_reasons: list(&v, "reasons")?
            .iter()
            .map(reason)
            .collect::<Result<_, _>>()?,
    })
}

impl<P: Ports> OnboardingModule<P> {
    pub(crate) async fn measures(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetMeasures>,
        request: GetMeasuresRequest,
    ) -> Result<GetMeasuresResponse, Fault> {
        let from = request.from_date.to_string();
        let to = request.to_date.to_string();
        // Both are written `YYYY-MM-DD`, so their order is that of the text.
        if to < from {
            return Err(Fault::invalid("to_date"));
        }
        let journey = request.journey_code.as_ref().map(|c| c.as_str().to_owned());
        let channel = request.channel.map(OnboardingChannel::code);
        let rows = ctx
            .read_boxed(|rx| {
                let (from, to, journey) = (from.as_str(), to.as_str(), journey.as_deref());
                Box::pin(async move {
                    let params = (from, to, journey, channel);
                    Ok::<_, Fault>(rx.all::<Measures>(params).await?)
                })
            })
            .await?;
        Ok(GetMeasuresResponse {
            measures: rows
                .iter()
                .map(|r| measure(&r.0))
                .collect::<Result<_, _>>()?,
            as_of: self.clock.now(),
        })
    }
}

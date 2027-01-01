// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The overview of the own security (`TRS-001` to `TRS-003`).

use std::sync::Arc;

use kit_contract::{Admitted, Code};
use kit_db::{Context, Tx};
use tokio::task::JoinSet;
use tokio::time::timeout;

use crate::fault::Fault;
use crate::module::{TrustModule, row};
use crate::once::Once;
use crate::ports::{Attention, Ports};
use crate::queries::{HasCode, PutOff, PutOffNow, StopRow};
use crate::{
    GetSecurityOverviewRequest, GetSecurityOverviewResponse, PutOffPointRequest,
    PutOffPointResponse, TrustHint, TrustPoint, TrustPointCode as Point, TrustStopState, op,
};

/// The points of §18, most important first: code, action, page, and whether it can be put off.
const POINTS: [(Point, &str, &str, bool); 12] = [
    (Point::OpenReportOrStop, "show", "trust.stop", false),
    (
        Point::NewPhoneOrRecovery,
        "confirm_own_or_stop",
        "identity.phones",
        false,
    ),
    (Point::Biometry, "switch_on", "identity.biometry", true),
    (
        Point::SecondProof,
        "add_second_proof",
        "identity.phones",
        true,
    ),
    (Point::Pin, "change_pin", "identity.pin", true),
    (Point::OldPhones, "remove_phone", "identity.phones", true),
    (Point::StopCode, "make_stop_code", "trust.stop_code", true),
    (Point::MessageAddress, "add_email", "parties.contacts", true),
    (
        Point::Notifications,
        "open_settings",
        "phone.settings",
        true,
    ),
    (
        Point::SystemOutdated,
        "update_system",
        "phone.settings",
        true,
    ),
    (Point::Partners, "review_partners", "partners.access", true),
    (Point::Limits, "lower_limit", "limits.own", true),
];

fn point(code: Point, found: Attention, action: &str, page: &str) -> Result<TrustPoint, Fault> {
    let parse = |text| Code::parse(text).map_err(|_| Fault::Damaged("point"));
    Ok(TrustPoint {
        code,
        reference: found.reference,
        since: found.since,
        action: parse(action)?,
        page: parse(page)?,
    })
}

fn plain(needed: bool) -> Attention {
    Attention {
        needed,
        since: None,
        reference: None,
    }
}

impl<P: Ports> TrustModule<P> {
    pub(crate) async fn overview(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetSecurityOverview>,
        request: GetSecurityOverviewRequest,
    ) -> Result<GetSecurityOverviewResponse, Fault> {
        let principal = admitted.principal();
        let (party, _) = self.whose(principal, None).await?;
        let device = principal.device().map(|d| d.id);
        let id = row(party.to_bytes());
        let (stopped, code, put_off) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let stop = rx.optional::<StopRow>((id,)).await?;
                    let stopped = stop.is_some_and(|s| s.0 != TrustStopState::None.code());
                    let code = rx.optional::<HasCode>((id,)).await?;
                    let put_off = rx.all::<PutOffNow>((id,)).await?;
                    Ok::<_, Fault>((stopped, code.is_some_and(|c| c.0), put_off))
                })
            })
            .await?;
        let shown = |(code, _, _, may): &(Point, &str, &str, bool)| {
            !*may || !put_off.iter().any(|(word,)| word == code.code())
        };
        let mut found: Vec<Option<Attention>> = Vec::new();
        let mut asked = JoinSet::new();
        for (place, entry) in POINTS.iter().enumerate() {
            let own = match entry.0 {
                _ if !shown(entry) => Some(plain(false)),
                Point::OpenReportOrStop => Some(plain(stopped)),
                Point::StopCode => Some(plain(!code)),
                Point::SystemOutdated => {
                    Some(plain(request.system_outdated == Some(TrustHint::Yes)))
                }
                Point::Notifications => Some(plain(request.notifications_off == Some(true))),
                wanted => {
                    let (ports, limit) = (Arc::clone(&self.ports), self.timing.point);
                    asked.spawn(P::beside(async move {
                        let said = timeout(limit, ports.attention(party, device, wanted)).await;
                        (place, said.ok().flatten())
                    }));
                    None
                }
            };
            found.push(own);
        }
        while let Some(answer) = asked.join_next().await {
            if let Ok((place, said)) = answer
                && let Some(slot) = found.get_mut(place)
            {
                *slot = said;
            }
        }
        let incomplete = found.iter().any(Option::is_none);
        let points = POINTS
            .iter()
            .zip(found)
            .filter_map(|(entry, found)| Some((entry, found.filter(|f| f.needed)?)))
            .map(|(entry, found)| point(entry.0, found, entry.1, entry.2))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(GetSecurityOverviewResponse {
            nothing_needs_attention: points.is_empty() && !incomplete,
            points,
            incomplete,
        })
    }

    pub(crate) async fn put_off(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PutOffPoint>,
        request: PutOffPointRequest,
    ) -> Result<PutOffPointResponse, Fault> {
        let (party, _) = self.whose(admitted.principal(), None).await?;
        let may = POINTS.iter().any(|p| p.0 == request.point && p.3);
        if !may {
            return Err(Fault::invalid("point"));
        }
        let once = Once::of(&self.keys, admitted, &request, &party.to_string())?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let params = (row(party.to_bytes()), request.point.code());
        let (until,) = tx
            .optional::<PutOff>(params)
            .await?
            .ok_or(Fault::Damaged("put off"))?;
        let answer = PutOffPointResponse { until: until.0 };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }
}

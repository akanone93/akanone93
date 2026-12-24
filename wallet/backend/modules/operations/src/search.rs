// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `ops.SearchCustomers` (`OPS-010` to `OPS-012`, `OPS-017`, `OPS-018`).

use kit_class::Purpose;
use kit_contract::{Admitted, Code, Principal};
use kit_db::{Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_ids::{PartyId, StaffId};

use crate::fault::Fault;
use crate::peers::{Criterion, Peers};
use crate::queries::{CountSearch, KeepResult, OwnParties};
use crate::{
    OpsAccessRefused, OpsError, OpsEvent, OpsMatch, OpsSearchKind, SearchCustomersRequest,
    SearchCustomersResponse, op,
};

const OPERATION: &str = "ops.SearchCustomers";

/// The one purpose for which the value searched for is read.
struct Looking;

impl Purpose for Looking {
    fn name(&self) -> &'static str {
        OPERATION
    }
}

/// The bounds of `ops.searchMaxResults` and `ops.searchDailyMax`; a setting outside them
/// is brought inside.
const RESULTS: (u32, u32) = (1, 20);
const DAILY: (u32, u32) = (20, 2000);

/// Whether the value has the one exact form of its kind: no part of a value, no wildcard.
pub(crate) fn exact(kind: OpsSearchKind, value: &str, name_part: Option<&str>) -> bool {
    let digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
    let plain = |text: &str| text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    let long = |low: usize, high: usize, text: &str| (low..=high).contains(&text.len());
    if kind == OpsSearchKind::CardLastFour {
        let name = name_part.is_some_and(|name| {
            name.chars().filter(|c| c.is_alphabetic()).count() >= 3
                && name
                    .chars()
                    .all(|c| c.is_alphabetic() || " '-.".contains(c))
                && name.len() <= 100
        });
        return name && value.len() == 4 && digits(value);
    }
    name_part.is_none()
        && match kind {
            OpsSearchKind::Phone => {
                let number = value.strip_prefix('+').unwrap_or(value);
                long(8, 15, number) && digits(number)
            }
            OpsSearchKind::IdentityNumber => long(5, 32, value) && plain(value),
            OpsSearchKind::WalletNumber => long(6, 34, value) && plain(value),
            OpsSearchKind::MovementReference => kit_ids::MovementId::parse(value).is_ok(),
            OpsSearchKind::PartyId => PartyId::parse(value).is_ok(),
            OpsSearchKind::CardLastFour => false,
        }
}

fn kind_word(kind: OpsSearchKind) -> &'static str {
    match kind {
        OpsSearchKind::Phone => "phone",
        OpsSearchKind::IdentityNumber => "identity_number",
        OpsSearchKind::WalletNumber => "wallet_number",
        OpsSearchKind::CardLastFour => "card_last_four",
        OpsSearchKind::MovementReference => "movement_reference",
        OpsSearchKind::PartyId => "party_id",
    }
}

/// Takes one of the searches of the day. It is committed before anything is looked up, so
/// a search that is refused or breaks off is counted too.
async fn count<P: Peers>(
    peers: &P,
    context: &mut Context,
    id: RowId,
    person: StaffId,
    kind: OpsSearchKind,
) -> Result<(), Fault> {
    let max = peers.search_daily_max().clamp(DAILY.0, DAILY.1);
    let max = i32::try_from(max).unwrap_or(20);
    let (staff, word) = (person.to_string(), kind_word(kind));
    let added = context
        .transaction_boxed(Cause::operation(OPERATION), |tx| {
            let staff = staff.clone();
            Box::pin(async move {
                let added = tx.run::<CountSearch>((id, &staff, word, max)).await?;
                Ok::<_, Fault>(added)
            })
        })
        .await?;
    if added == 1 {
        return Ok(());
    }
    peers.alert(person, "WLT-2504").await;
    Err(Fault::Own(OpsError::SearchLimit))
}

/// Why the records may not be shown to this person, if they may not.
async fn closed<P: Peers>(
    peers: &P,
    context: &mut Context,
    pass: &Principal,
    person: StaffId,
    parties: &[PartyId],
) -> Result<Option<(PartyId, OpsError)>, Fault> {
    if parties.is_empty() {
        return Ok(None);
    }
    let unit = peers.unit_of(pass, person).await?;
    let unit = unit.ok_or(Fault::General(GeneralError::NotAllowed))?;
    let ids: Vec<String> = parties.iter().map(ToString::to_string).collect();
    let staff = person.to_string();
    let own = context
        .read_boxed(|rx| {
            let (ids, staff, unit) = (ids.clone(), staff.clone(), unit.clone());
            Box::pin(async move {
                let found = rx
                    .optional::<OwnParties>((&ids, &staff, unit.as_str()))
                    .await?;
                Ok::<_, Fault>(found)
            })
        })
        .await?;
    if let Some((party,)) = own {
        let party =
            PartyId::parse(&party).map_err(|_| Fault::General(GeneralError::StoppedForSafety))?;
        return Ok(Some((party, OpsError::OwnOrRelatedRecord)));
    }
    let signed = pass.evidence().signed();
    if signed.is_some_and(|s| s.holds("wallet.ops.view.protected")) {
        return Ok(None);
    }
    let protected = peers.protected(pass, parties).await?;
    Ok(protected
        .first()
        .map(|party| (*party, OpsError::ProtectedRecord)))
}

/// Writes what came of the search, and with a refusal its event, in one transaction.
async fn record(
    context: &mut Context,
    id: RowId,
    person: StaffId,
    results: usize,
    refused: Option<(PartyId, &'static str)>,
) -> Result<(), Fault> {
    let results = i32::try_from(results).unwrap_or(0);
    let code = match refused {
        Some((_, code)) => {
            Some(Code::parse(code).map_err(|_| Fault::General(GeneralError::StoppedForSafety))?)
        }
        None => None,
    };
    context
        .transaction_boxed(Cause::operation(OPERATION), |tx| {
            let code = code.clone();
            Box::pin(async move {
                let word = refused.map(|(_, code)| code);
                tx.run::<KeepResult>((id, results, word)).await?;
                if let (Some((party_id, _)), Some(error_code)) = (refused, code) {
                    let event = OpsAccessRefused {
                        staff_id: person,
                        party_id,
                        error_code,
                    };
                    kit_events::write(tx, party_id, &OpsEvent::AccessRefused(event)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
}

pub(crate) async fn search<P: Peers>(
    peers: &P,
    context: &mut Context,
    id: RowId,
    admitted: &Admitted<op::SearchCustomers>,
    request: SearchCustomersRequest,
) -> Result<SearchCustomersResponse, Fault> {
    let pass = admitted.principal();
    let person = pass
        .staff_id()
        .ok_or(Fault::General(GeneralError::NotAllowed))?;
    let value = request.value.reveal_for(&Looking).as_str();
    let name_part = request
        .name_part
        .as_ref()
        .map(|name| name.reveal_for(&Looking).as_str());
    if !exact(request.kind, value, name_part) {
        return Err(Fault::Own(OpsError::SearchNotExact));
    }
    count(peers, context, id, person, request.kind).await?;
    let limit = peers.search_max_results().clamp(RESULTS.0, RESULTS.1);
    let criterion = Criterion {
        kind: request.kind,
        value,
        name_part,
        limit,
    };
    let mut matches: Vec<OpsMatch> = peers.find(pass, criterion).await?;
    let parties: Vec<PartyId> = matches.iter().map(|m| m.party_id).collect();
    if let Some((party, error)) = closed(peers, context, pass, person, &parties).await? {
        let code = match error {
            OpsError::ProtectedRecord => "WLT-2508",
            _ => "WLT-2507",
        };
        record(context, id, person, 0, Some((party, code))).await?;
        peers.alert(person, code).await;
        return Err(Fault::Own(error));
    }
    // The other part may return more than it was asked for.
    matches.truncate(usize::try_from(limit).unwrap_or(1));
    record(context, id, person, matches.len(), None).await?;
    Ok(SearchCustomersResponse { matches })
}

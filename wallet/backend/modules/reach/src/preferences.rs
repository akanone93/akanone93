// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `reach.GetPreferences` and `SetPreferences` (`reach.md` §2.2). The preferences are always
//! those of the signed-in person: no request names another, so that neither an agent nor anybody
//! who acts for somebody sets theirs.

use kit_contract::{Admitted, Code, Declared};
use kit_db::{Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::PartyId;

use crate::fault::{Fault, refusal};
use crate::once::Once;
use crate::queries::{PreferenceRow, ReadMember, ReadPreference, SavePreference};
use crate::tell::tell;
use crate::window::window_of;
use crate::{
    GetPreferencesResponse, ReachCalendar, ReachError, ReachEvent, ReachLight, ReachMode,
    ReachPreference, ReachPreferenceChanged, ReachUssd, SetPreferencesRequest,
    SetPreferencesResponse, op,
};
use kit_contract::Refusal;

/// The person who is signed in; nobody else's preferences can be named.
pub(crate) fn own<O: Declared>(admitted: &Admitted<O>) -> Result<PartyId, Fault> {
    let party = admitted.principal().party();
    party.ok_or(Fault::General(GeneralError::NotAuthenticated))
}

pub(crate) fn row_of(party: PartyId) -> RowId {
    RowId::new(party.to_bytes())
}

/// The preferences of a person who has never set one.
fn untouched() -> PreferenceRow {
    let word = str::to_owned;
    (
        word("standard"),
        word("auto"),
        word("local"),
        false,
        false,
        None,
        0,
    )
}

fn shown(row: &PreferenceRow, window: Option<Code>) -> Result<ReachPreference, Fault> {
    let damaged = || Fault::Damaged("preference");
    let (mode, light, calendar, read_aloud, speak_pin_digits, ussd, version) = row;
    let ussd = match ussd {
        Some(word) => Some(ReachUssd::of(word).ok_or_else(damaged)?),
        None => None,
    };
    Ok(ReachPreference {
        mode: ReachMode::of(mode).ok_or_else(damaged)?,
        light: ReachLight::of(light).ok_or_else(damaged)?,
        calendar: ReachCalendar::of(calendar).ok_or_else(damaged)?,
        read_aloud: *read_aloud,
        speak_pin_digits: *speak_pin_digits,
        ussd,
        window,
        etag: Code::parse(&version.to_string()).map_err(|_| damaged())?,
    })
}

pub(crate) async fn get(
    ctx: &mut Context,
    admitted: &Admitted<op::GetPreferences>,
) -> Result<GetPreferencesResponse, Refusal<ReachError>> {
    let party = row_of(own(admitted).map_err(refusal)?);
    let window = window_of(ctx, party).await.map_err(refusal)?;
    let row = ctx
        .read_boxed(|rx| Box::pin(async move { rx.optional::<ReadPreference>((party,)).await }))
        .await
        .map_err(|error| refusal(Fault::Database(error)))?;
    let preference = shown(&row.unwrap_or_else(untouched), window).map_err(refusal)?;
    Ok(GetPreferencesResponse { preference })
}

/// The row after the request.
fn merged(old: &PreferenceRow, request: &SetPreferencesRequest) -> PreferenceRow {
    let word = |new: Option<&str>, old: &String| new.map_or_else(|| old.clone(), str::to_owned);
    let ussd = request.ussd.map(|ussd| ussd.code().to_owned());
    (
        word(request.mode.map(ReachMode::code), &old.0),
        word(request.light.map(ReachLight::code), &old.1),
        word(request.calendar.map(ReachCalendar::code), &old.2),
        request.read_aloud.unwrap_or(old.3),
        request.speak_pin_digits.unwrap_or(old.4),
        ussd.or_else(|| old.5.clone()),
        old.6,
    )
}

/// The fields that differ, each with its new value as a code.
fn changes(old: &PreferenceRow, new: &PreferenceRow) -> Vec<(&'static str, String)> {
    let switch = |on: bool| if on { "on" } else { "off" }.to_owned();
    let fields = [
        ("mode", old.0 != new.0, new.0.clone()),
        ("light", old.1 != new.1, new.1.clone()),
        ("calendar", old.2 != new.2, new.2.clone()),
        ("read_aloud", old.3 != new.3, switch(new.3)),
        ("speak_pin_digits", old.4 != new.4, switch(new.4)),
        ("ussd", old.5 != new.5, new.5.clone().unwrap_or_default()),
    ];
    let changed = fields.into_iter().filter(|field| field.1);
    changed.map(|(name, _, value)| (name, value)).collect()
}

async fn announce(tx: &mut Tx<'_>, party: PartyId, field: &str, value: &str) -> Result<(), Fault> {
    let code = |text: &str| Code::parse(text).map_err(|_| Fault::Damaged("preference"));
    let event = ReachEvent::PreferenceChanged(ReachPreferenceChanged {
        party_id: party,
        field: code(field)?,
        value_code: code(value)?,
    });
    tell(tx, &party.to_string(), event).await
}

async fn change(
    tx: &mut Tx<'_>,
    party: PartyId,
    request: &SetPreferencesRequest,
) -> Result<SetPreferencesResponse, Fault> {
    let read = request.etag.as_str().parse::<i64>();
    let read = read.map_err(|_| Fault::invalid("etag"))?;
    let row = row_of(party);
    let old = tx.optional::<ReadPreference>((row,)).await?;
    let old = old.unwrap_or_else(untouched);
    let moved = || Fault::General(GeneralError::ChangedMeanwhile);
    if old.6 != read {
        return Err(moved());
    }
    let mut new = merged(&old, request);
    let params = (
        row,
        read,
        &*new.0,
        &*new.1,
        &*new.2,
        new.3,
        new.4,
        new.5.as_deref(),
    );
    new.6 = tx
        .optional::<SavePreference>(params)
        .await?
        .ok_or_else(moved)?
        .0;
    for (field, value) in changes(&old, &new) {
        announce(tx, party, field, &value).await?;
    }
    let member = tx.optional::<ReadMember>((row,)).await?;
    let member = member.filter(|(_, state)| state != "none");
    let window = member.and_then(|(window, _)| Code::parse(&window).ok());
    let preference = shown(&new, window)?;
    Ok(SetPreferencesResponse { preference })
}

async fn once(
    tx: &mut Tx<'_>,
    admitted: &Admitted<op::SetPreferences>,
    request: &SetPreferencesRequest,
) -> Result<SetPreferencesResponse, Fault> {
    let party = own(admitted)?;
    let (key, first) = Once::take(tx, admitted, request).await?;
    if let Some(first) = first {
        return Ok(first);
    }
    let answer = change(tx, party, request).await?;
    key.keep(tx, &answer).await?;
    Ok(answer)
}

pub(crate) async fn set(
    tx: &mut Tx<'_>,
    admitted: &Admitted<op::SetPreferences>,
    request: SetPreferencesRequest,
) -> Result<SetPreferencesResponse, Refusal<ReachError>> {
    once(tx, admitted, &request).await.map_err(refusal)
}

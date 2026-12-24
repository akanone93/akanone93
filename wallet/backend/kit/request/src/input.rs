// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What is checked of a request before its content is used: size, depth and number of parts
//! (`SCR-050`, `SCR-055`), the deadline (`ARC-033`), pages (`ARC-032`), the fields of each kind
//! of caller (`SCR-052`) and the holder by which a query finds an object (`SCR-051`).

use std::collections::BTreeSet;
use std::time::Duration;

use kit_contract::{Body, Caller, EntityRef, Object, Principal, Value};
use kit_errors::GeneralError;
use kit_ids::Instant;

/// The most entries of a page.
pub const MAX_PAGE: usize = 100;
/// The deepest nesting of a request.
const DEPTH: usize = 32;
/// The most objects, lists and members together.
const PARTS: usize = 10_000;
/// The longest deadline that a caller can ask for.
const LONGEST_WAIT: Duration = Duration::from_secs(60);

const REFUSED: GeneralError = GeneralError::InvalidRequest { field: "request" };

/// One open object with the names it has had, or one open list.
struct Open(Option<BTreeSet<String>>);

/// The place after the closing quote of the string that starts at `start`.
fn end_of_string(bytes: &[u8], start: usize) -> Option<usize> {
    let mut escaped = false;
    for (place, byte) in bytes.iter().enumerate().skip(start.checked_add(1)?) {
        match byte {
            b'"' if !escaped => return place.checked_add(1),
            b'\\' => escaped = !escaped,
            _ => escaped = false,
        }
    }
    None
}

fn is_name(bytes: &[u8], after: usize) -> bool {
    let rest = bytes.get(after..).unwrap_or_default();
    rest.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b':')
}

/// Depth, number of parts and doubled names, before anything is built from the bytes.
fn shape(bytes: &[u8]) -> Result<(), GeneralError> {
    let mut open: Vec<Open> = Vec::new();
    let (mut place, mut parts) = (0_usize, 0_usize);
    while let Some(byte) = bytes.get(place) {
        let mut next = place.saturating_add(1);
        match byte {
            b'{' => open.push(Open(Some(BTreeSet::new()))),
            b'[' => open.push(Open(None)),
            b'}' | b']' => {
                open.pop().ok_or(REFUSED)?;
            }
            b',' => parts = parts.saturating_add(1),
            b'"' => {
                next = end_of_string(bytes, place).ok_or(REFUSED)?;
                let names = open.last_mut().and_then(|o| o.0.as_mut());
                if let Some(names) = names.filter(|_| is_name(bytes, next)) {
                    let quoted = bytes.get(place..next).ok_or(REFUSED)?;
                    let name = serde_json::from_slice(quoted).map_err(|_| REFUSED)?;
                    if !names.insert(name) {
                        return Err(REFUSED);
                    }
                }
            }
            _ => {}
        }
        if matches!(byte, b'{' | b'[') {
            parts = parts.saturating_add(1);
        }
        if open.len() > DEPTH || parts > PARTS {
            return Err(REFUSED);
        }
        place = next;
    }
    Ok(())
}

/// Reads the body of a request: at most `most` bytes (`api.maxBodySize`), one object, not too
/// deep, not too many parts and no name twice. Unknown fields are refused by the message type.
///
/// # Errors
/// `WLT-0002`.
pub fn read_body(bytes: &[u8], most: usize) -> Result<Body, GeneralError> {
    if bytes.len() > most {
        return Err(REFUSED);
    }
    shape(bytes)?;
    match serde_json::from_slice::<Value>(bytes) {
        Ok(value @ Value::Object(_)) => Ok(Body::new(value)),
        _ => Err(REFUSED),
    }
}

/// The moment after which nobody waits: what the caller asked for, at most 60 s, or the setting
/// `api.defaultDeadline`.
#[must_use]
pub fn deadline(asked: Option<Duration>, default: Duration, now: Instant) -> Instant {
    let wait = asked.unwrap_or(default).min(LONGEST_WAIT);
    let millis = i64::try_from(wait.as_millis()).unwrap_or(0);
    let end = now.unix_millis().saturating_add(millis);
    Instant::from_unix_millis(end).unwrap_or(now)
}

/// The size of a page: what was asked for, or the most.
///
/// # Errors
/// `WLT-0002` for none and for more than 100.
pub fn page_size(asked: Option<u64>) -> Result<usize, GeneralError> {
    let size = asked.map_or(Ok(MAX_PAGE), usize::try_from);
    match size {
        Ok(size) if (1..=MAX_PAGE).contains(&size) => Ok(size),
        _ => Err(GeneralError::InvalidRequest { field: "page_size" }),
    }
}

/// Cuts a page out of what a query with the limit `size + 1` has found, and says whether more
/// follows.
#[must_use]
pub fn page<T>(mut found: Vec<T>, size: usize) -> (Vec<T>, bool) {
    let size = size.min(MAX_PAGE);
    let more = found.len() > size;
    found.truncate(size);
    (found, more)
}

/// Whose objects a caller reaches. A query for an object takes it as a condition, so that the
/// object of somebody else and one that does not exist give the same empty answer in the same
/// time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holder(String);

impl Holder {
    /// The party for which the person acts, otherwise the person.
    ///
    /// # Errors
    /// `WLT-0003` without a signed-in person.
    pub fn of(principal: &Principal) -> Result<Self, GeneralError> {
        let whom = principal.acting_for().map(|a| a.whom().to_string());
        let own = principal.party().map(|party| party.to_string());
        let holder = own.map(|own| whom.unwrap_or(own));
        holder.map(Self).ok_or(GeneralError::NotAuthenticated)
    }

    /// The ID for the condition of the query.
    #[must_use]
    pub fn id(&self) -> Option<EntityRef> {
        EntityRef::parse(&self.0).ok()
    }
}

/// What a query with the holder has found.
///
/// # Errors
/// `WLT-0004` for nothing.
pub fn found<T>(row: Option<T>) -> Result<T, GeneralError> {
    row.ok_or(GeneralError::NotFound)
}

/// The fields that each kind of caller may set and see (`SCR-052`). A kind without a row may do
/// neither.
#[derive(Clone, Copy, Debug)]
pub struct Visible(pub &'static [(Caller, &'static [&'static str])]);

impl Visible {
    fn of(&self, caller: Caller) -> &'static [&'static str] {
        let row = self.0.iter().find(|(known, _)| *known == caller);
        row.map_or(&[], |(_, fields)| fields)
    }

    /// Refuses a request with a field that this caller may not set.
    ///
    /// # Errors
    /// `WLT-0002`.
    pub fn settable(&self, caller: Caller, request: &Object) -> Result<(), GeneralError> {
        let own = self.of(caller);
        let fits = request.keys().all(|name| own.contains(&name.as_str()));
        fits.then_some(()).ok_or(REFUSED)
    }

    /// Removes from an answer what this caller may not see.
    pub fn keep(&self, caller: Caller, answer: &mut Object) {
        let own = self.of(caller);
        answer.retain(|name, _| own.contains(&name.as_str()));
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A signal as an OCSF detection finding in a syslog message (RFC 5424), framed by its length
//! (RFC 6587), so that no content can begin a second message.

use proofs::{Value, Word as _};
use serde_json::{Map, Value as Json, json};

use crate::{Entry, Severity, Signal};

/// The facility "log audit" of syslog.
const FACILITY: u8 = 13;

fn severity(severity: Severity) -> (u8, u8) {
    // OCSF severity_id and syslog severity.
    match severity {
        Severity::Low => (2, 5),
        Severity::Medium => (3, 4),
        Severity::High => (4, 3),
        Severity::Highest => (5, 2),
    }
}

/// A header value of syslog: printable ASCII without a space.
fn header(text: &str) -> &str {
    let printable = text.bytes().all(|byte| byte.is_ascii_graphic());
    if !text.is_empty() && text.len() <= 48 && printable {
        text
    } else {
        "-"
    }
}

/// The members of a body that are passed on.
const NAMES: [&str; 13] = [
    "part",
    "instance",
    "build",
    "kind",
    "op",
    "peer",
    "principal",
    "subjects",
    "result",
    "size",
    "trace",
    "source",
    "at",
];

/// The members of the body, as JSON; an unreadable record gives none.
fn told(entry: &str) -> Map<String, Json> {
    let members = Entry::read(entry).and_then(|entry| entry.members());
    let Ok(mut members) = members else {
        return Map::new();
    };
    let mut out = Map::new();
    for name in NAMES {
        match members.take(name) {
            Some(Value::Text(text)) => out.insert(name.to_owned(), Json::String(text)),
            Some(Value::List(list)) => out.insert(name.to_owned(), json!(list)),
            None => None,
        };
    }
    out
}

/// The message for one signal. `uid` is the chain and number: the same record has the same
/// `uid` at every delivery, and `repeat` marks one that may have been sent before.
#[must_use]
pub fn frame(uid: &str, entry: &str, repeat: bool) -> Vec<u8> {
    let mut body = told(entry);
    let text = |body: &Map<String, Json>, name: &str| {
        let found = body.get(name).and_then(Json::as_str);
        found.unwrap_or_default().to_owned()
    };
    let code = text(&body, "op");
    let signal = Signal::of(&code);
    let count = u64::read(&text(&body, "size")).unwrap_or(0);
    let known = signal.map_or(Severity::Highest, |signal| signal.severity_at(count));
    let (ocsf, syslog) = severity(known);
    let at = u64::read(&text(&body, "at")).unwrap_or(0);
    let title = signal.map_or("unreadable", Signal::code);
    let host = text(&body, "instance");
    if repeat {
        body.insert("repeat".to_owned(), json!("true"));
    }
    let message = json!({
        "category_uid": 2, "class_uid": 2004, "type_uid": 200_401, "activity_id": 1,
        "severity_id": ocsf, "time": at,
        "metadata": { "version": "1.3.0", "uid": uid,
                      "product": { "name": "wallet", "vendor_name": "wallet" } },
        "finding_info": { "uid": uid, "title": title },
        "unmapped": body,
    });
    let priority = u16::from(FACILITY)
        .saturating_mul(8)
        .saturating_add(u16::from(syslog));
    let time = timestamp(at);
    let text = format!(
        "<{priority}>1 {time} {} wallet - {title} - {message}",
        header(&host)
    );
    format!("{} {text}", text.len()).into_bytes()
}

/// `YYYY-MM-DDTHH:MM:SS.sssZ` for a moment in ms.
fn timestamp(millis: u64) -> String {
    let parts = || {
        let (seconds, milli) = (millis.checked_div(1000)?, millis.checked_rem(1000)?);
        let (days, rest) = (seconds.checked_div(86_400)?, seconds.checked_rem(86_400)?);
        let (year, month, day) = civil(days)?;
        let (hour, rest) = (rest.checked_div(3600)?, rest.checked_rem(3600)?);
        let (minute, second) = (rest.checked_div(60)?, rest.checked_rem(60)?);
        Some(format!(
            "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{milli:03}Z"
        ))
    };
    parts().unwrap_or_else(|| "-".to_owned())
}

/// The date of a day after 1970-01-01, in the Gregorian calendar.
fn civil(days: u64) -> Option<(u64, u64, u64)> {
    let z = days.checked_add(719_468)?;
    let era = z.checked_div(146_097)?;
    let doe = z.checked_rem(146_097)?;
    let leap = doe
        .checked_sub(doe.checked_div(1460)?)?
        .checked_add(doe.checked_div(36_524)?)?
        .checked_sub(doe.checked_div(146_096)?)?;
    let yoe = leap.checked_div(365)?;
    let before = yoe
        .checked_mul(365)?
        .checked_add(yoe.checked_div(4)?)?
        .checked_sub(yoe.checked_div(100)?)?;
    let doy = doe.checked_sub(before)?;
    let mp = doy.checked_mul(5)?.checked_add(2)?.checked_div(153)?;
    let day = doy
        .checked_sub(mp.checked_mul(153)?.checked_add(2)?.checked_div(5)?)?
        .checked_add(1)?;
    let month = if mp < 10 {
        mp.checked_add(3)?
    } else {
        mp.checked_sub(9)?
    };
    let year = yoe
        .checked_add(era.checked_mul(400)?)?
        .checked_add(u64::from(month <= 2))?;
    Some((year, month, day))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: SCR-121.
    #[test]
    fn times_are_written_as_the_calendar_has_them() {
        assert_eq!(timestamp(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(timestamp(951_827_696_007), "2000-02-29T12:34:56.007Z");
        assert_eq!(timestamp(1_798_761_599_999), "2026-12-31T23:59:59.999Z");
    }
}

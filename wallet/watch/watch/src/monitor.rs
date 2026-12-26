// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signals go on to the monitoring of the institution, from here and from nowhere else
//! (security §5, SCR-121): in the order in which the watch took them, as OCSF detection
//! findings in syslog messages (RFC 5424) framed by their length (RFC 6587). They wait in the
//! database of the watch for as long as the target is away; nothing is removed.

use core::future::Future;
use std::time::Duration;

use proofs::Word as _;
use serde_json::{Map, Value as Json, json};
use wallet_verify::roots::Signer;
use wallet_verify::{Archive, Entry, Fault};

use crate::signal::severity;
use crate::verdict::Unseal;
use crate::{Watch, db};

/// The collector of the institution, over syslog with TLS.
pub trait MonitoringTarget: Send + Sync {
    /// Sends one framed message.
    ///
    /// # Errors
    /// [`Fault::Store`] if the target has not taken it.
    fn send(&self, frame: &[u8]) -> impl Future<Output = Result<(), Fault>> + Send;
}

/// The facility "log audit" of syslog.
const FACILITY: u16 = 13;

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
    let members = Entry::read(entry.as_bytes()).and_then(|entry| {
        proofs::Object::read(entry.body.as_bytes(), wallet_verify::ENTRY_LIMIT)
            .map_err(|_| Fault::Form)
    });
    let Ok(mut members) = members else {
        return Map::new();
    };
    let mut out = Map::new();
    for name in NAMES {
        match members.take(name) {
            Some(proofs::Value::Text(text)) => out.insert(name.to_owned(), Json::String(text)),
            Some(proofs::Value::List(list)) => out.insert(name.to_owned(), json!(list)),
            None => None,
        };
    }
    out
}

/// The message for one signal. `uid` is the chain and number: the same record has the same
/// `uid` at every delivery, and `repeat` marks one that may have been sent before.
fn frame(uid: &str, entry: &str, repeat: bool) -> Vec<u8> {
    let mut body = told(entry);
    let text = |body: &Map<String, Json>, name: &str| {
        let found = body.get(name).and_then(Json::as_str);
        found.unwrap_or_default().to_owned()
    };
    let code = text(&body, "op");
    // What cannot be read counts as the worst.
    let listed = severity(&code);
    let count = u64::read(&text(&body, "size")).unwrap_or(0);
    let many = [
        ("call_refused", 20),
        ("file_refused", 5),
        ("callback_refused", 10),
    ];
    let high = many
        .iter()
        .any(|(name, from)| *name == code && count >= *from);
    let ocsf: u8 = if high { 4 } else { listed.unwrap_or(5) };
    let syslog: u16 = match ocsf {
        2 => 5,
        3 => 4,
        4 => 3,
        _ => 2,
    };
    let at = u64::read(&text(&body, "at")).unwrap_or(0);
    let title = if listed.is_some() {
        code.as_str()
    } else {
        "unreadable"
    };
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
    let priority = FACILITY.saturating_mul(8).saturating_add(syslog);
    let time = timestamp(at);
    let text = format!(
        "<{priority}>1 {time} {} wallet - {title} - {message}",
        header(&host)
    );
    format!("{} {text}", text.len()).into_bytes()
}

/// One signal that waits.
type Waiting = (i64, String, i64, String, i32);

const NEXT: &str = "UPDATE watch.signal_out SET tried = least(tried, 1000000) + 1 WHERE n IN \
    (SELECT n FROM watch.signal_out WHERE sent_at IS NULL ORDER BY n LIMIT 100) \
    RETURNING n, stream, seq, entry, tried";
const SENT: &str = "UPDATE watch.signal_out SET sent_at = clock_timestamp() \
    WHERE n = ANY($1) AND sent_at IS NULL";

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    /// The next signals, noted as tried before any of them leaves.
    async fn next_signals(&self) -> Result<Vec<Waiting>, Fault> {
        let rows = self.db.lock().await.query(NEXT, &[]).await.map_err(db)?;
        let mut all: Vec<Waiting> = rows
            .iter()
            .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4)))
            .collect();
        all.sort_by_key(|one| one.0);
        Ok(all)
    }

    /// Sends what waits and returns how many were taken. Zero while another call delivers.
    /// The database is free while a message is on its way: the watch never waits for the
    /// monitoring.
    ///
    /// # Errors
    /// [`Fault::Store`] if the target or the database has not answered within `patience`; the
    /// rest waits for the next call.
    pub async fn forward(
        &self,
        target: &impl MonitoringTarget,
        patience: Duration,
    ) -> Result<usize, Fault> {
        let Ok(_alone) = self.forwarding.try_lock() else {
            return Ok(0);
        };
        let mut sent = 0_usize;
        loop {
            let batch = self.next_signals().await?;
            if batch.is_empty() {
                return Ok(sent);
            }
            let mut taken = Vec::new();
            for (n, stream, seq, entry, tried) in &batch {
                let message = frame(&format!("{stream}:{seq}"), entry, *tried > 1);
                let answer = tokio::time::timeout(patience, target.send(&message)).await;
                if !matches!(answer, Ok(Ok(()))) {
                    break;
                }
                taken.push(*n);
            }
            let client = self.db.lock().await;
            client.execute(SENT, &[&taken]).await.map_err(db)?;
            sent = sent.saturating_add(taken.len());
            if taken.len() != batch.len() {
                return Err(Fault::Store);
            }
        }
    }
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
    #![allow(clippy::unwrap_used, reason = "a failed step stops the test")]

    use super::*;

    // Verifies: SCR-121.
    #[test]
    fn times_are_written_as_the_calendar_has_them() {
        assert_eq!(timestamp(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(timestamp(951_827_696_007), "2000-02-29T12:34:56.007Z");
        assert_eq!(timestamp(1_798_761_599_999), "2026-12-31T23:59:59.999Z");
    }

    // Verifies: SCR-121.
    #[test]
    fn no_content_begins_a_second_message() {
        let mut body = proofs::Object::new();
        for (name, value) in [
            ("op", "call_refused\n<107>1 forged"),
            ("instance", "host name\r\n99 <1>"),
            ("peer", "a\u{0}b\"}"),
            ("at", "1000"),
        ] {
            body.put(name, proofs::Value::Text(value.to_owned()))
                .unwrap();
        }
        let entry = Entry::after((0, wallet_verify::start()), body.write()).unwrap();
        for text in [entry.write().unwrap().as_str(), "not a record\n<1>1"] {
            let message = String::from_utf8(frame("c:1", text, false)).unwrap();
            let (length, rest) = message.split_once(' ').unwrap();
            assert_eq!(length.parse::<usize>().unwrap(), rest.len());
            assert!(!rest.chars().any(char::is_control), "{rest}");
            assert!(rest.contains(" wallet - unreadable - {"));
            assert!(rest.contains("\"severity_id\":5"));
        }
    }
}

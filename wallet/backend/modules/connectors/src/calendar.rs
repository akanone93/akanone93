// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Business days of the institution's `calendar` document (`CFG-100`). No weekday is written
//! here, and a date that the calendar does not answer for is never guessed.

use configuration::calendar::day;
use kit_flow::{Boundary, Moment};
use serde_json::Value;

use crate::fault::Fault;
use crate::module::ConnectorModule;

/// Whether a date is a business day, or `None` where that is not known: no calendar, one that
/// names no weekend or every weekday as weekend, or a working weekday of a year without
/// entered holidays. A calendar that calls every day a business day is therefore not known.
pub(crate) fn business(calendar: Option<&Value>, date: &str) -> Option<bool> {
    let calendar = calendar?;
    let weekend = calendar.get("weekend")?.as_array()?;
    let mut days: Vec<i64> = weekend.iter().map(Value::as_i64).collect::<Option<_>>()?;
    days.sort_unstable();
    days.dedup();
    if days.is_empty() || days.len() >= 7 || days.iter().any(|d| !(1..=7).contains(d)) {
        return None;
    }
    let found = day(calendar, date)?;
    // A weekend day rests whatever the holidays are.
    (!found.provisional || !found.business).then_some(found.business)
}

impl ConnectorModule {
    /// Whether a file time may act on this date; where the calendar gives no answer, an item
    /// is opened once for the kind and date.
    pub(crate) async fn business_day(
        &self,
        ctx: &mut kit_db::Context,
        connector: &str,
        kind: &str,
        date: &str,
    ) -> Result<bool, Fault> {
        let calendar = self.ports().calendar(connector);
        if let Some(business) = business(calendar.as_deref(), date) {
            return Ok(business);
        }
        let subject = format!("{kind}:{date}");
        let boundary = Boundary::new("connector.BusinessDay", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(kit_db::Cause::operation("connector.FetchFiles"), |tx| {
            let subject = &subject;
            Box::pin(async move {
                self.open_item(tx, connector, "calendar_missing", subject)
                    .await
            })
        });
        done.await.map(|()| false)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::business;

    // Verifies: CFG-100.
    #[test]
    fn a_date_is_answered_by_the_calendar_alone() {
        // Weekend Friday and Saturday; the holiday of 2026 stands on a Sunday.
        let calendar = json!({"weekend": [5, 6], "holidays": [{"date": "2026-12-06"}]});
        let found = |date| business(Some(&calendar), date);
        assert_eq!(found("2026-12-04"), Some(false), "Friday");
        assert_eq!(found("2026-12-05"), Some(false), "Saturday");
        assert_eq!(found("2026-12-06"), Some(false), "holiday on a Sunday");
        assert_eq!(found("2026-12-13"), Some(true), "Sunday");
        assert_eq!(found("2027-12-05"), None, "a year without holidays");
        assert_eq!(found("2027-12-03"), Some(false), "weekend of that year");
        assert_eq!(found("no date"), None);
        assert_eq!(business(None, "2026-12-13"), None);
        for weekend in [
            json!([]),
            json!([1, 2, 3, 4, 5, 6, 7]),
            json!([0]),
            json!("6"),
        ] {
            let wrong = json!({"weekend": weekend, "holidays": [{"date": "2026-12-06"}]});
            assert_eq!(business(Some(&wrong), "2026-12-07"), None, "{wrong}");
        }
    }
}

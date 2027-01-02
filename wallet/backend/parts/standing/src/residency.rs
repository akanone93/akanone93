// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The residency table (`SCR-162`, `SCR-163`; security §6.4): where data of a class may be
//! stored, processed and copied, and to whom it may be sent. Without a row the answer is no.

use kit_ids::CalendarDate;
use kit_program::config::ConfigFault;
use serde_json::Value;

use crate::Release;

/// The kind of its document.
const KIND: &str = "residency";
/// The last day of a permit whose own cannot be read.
const ENDED: &str = "1970-01-01";

/// What is done with data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// It is kept.
    Store,
    /// It is worked with.
    Process,
    /// It is copied for the case of a loss.
    Copy,
    /// It goes to somebody else.
    Send,
}

impl Use {
    const fn word(self) -> &'static str {
        match self {
            Self::Store => "store",
            Self::Process => "process",
            Self::Copy => "copy",
            Self::Send => "send",
        }
    }
}

#[derive(Clone, Debug)]
struct Row {
    class: String,
    using: String,
    place: String,
    until: Option<CalendarDate>,
}

/// The table in force.
#[derive(Clone, Debug, Default)]
pub struct Residency {
    rows: Vec<Row>,
    stated: bool,
}

fn row(value: &Value) -> Option<Row> {
    let text = |name: &str| value.get(name).and_then(Value::as_str);
    let filled = |name| text(name).filter(|text| !text.trim().is_empty());
    // A row without its reason or document is no permit.
    filled("basis")?;
    filled("evidence")?;
    let using = filled("use").filter(|word| {
        let all = [Use::Store, Use::Process, Use::Copy, Use::Send];
        all.iter().any(|one| one.word() == *word)
    })?;
    // SCR-163: a permit whose end cannot be read has ended; it allows nothing and is told.
    let until = match value.get("until") {
        None => None,
        Some(day) => Some(match day.as_str().map(CalendarDate::parse) {
            Some(Ok(day)) => day,
            _ => CalendarDate::parse(ENDED).ok()?,
        }),
    };
    Some(Row {
        class: filled("class")?.to_owned(),
        using: using.to_owned(),
        place: filled("place")?.to_owned(),
        until,
    })
}

impl Residency {
    /// The table of the release; an empty one where it has none.
    ///
    /// # Errors
    /// A row that cannot be read. One that is left out in silence could be the one that ends.
    pub fn of(release: &Release) -> Result<Self, ConfigFault> {
        Self::read(release.documents(KIND).map(|(_, document)| document))
    }

    fn read<'a>(documents: impl Iterator<Item = &'a Value>) -> Result<Self, ConfigFault> {
        let mut table = Self::default();
        for document in documents {
            let Some(rows) = document.get("table") else {
                continue;
            };
            let rows = rows.as_array().map(|rows| rows.iter().map(row));
            let rows = rows.and_then(Iterator::collect::<Option<Vec<_>>>);
            table
                .rows
                .extend(rows.ok_or(ConfigFault::Invalid(KIND, "rows of a permit"))?);
            table.stated = true;
        }
        Ok(table)
    }

    /// The table of one document, for tests of what asks it.
    ///
    /// # Errors
    /// A row that cannot be read.
    #[cfg(any(test, feature = "testing"))]
    pub fn of_document(document: &Value) -> Result<Self, ConfigFault> {
        Self::read(std::iter::once(document))
    }

    /// Whether the institution has stated a table.
    #[must_use]
    pub const fn stated(&self) -> bool {
        self.stated
    }

    /// Whether data of this class may be used so at this place on this day. The last day of a
    /// permit counts. Who has no row for the class has none.
    #[must_use]
    pub fn allows(&self, class: &str, using: Use, place: &str, today: CalendarDate) -> bool {
        self.rows.iter().any(|row| {
            (row.class == class || row.class == "all")
                && row.using == using.word()
                && row.place == place
                && row.until.is_none_or(|last| today <= last)
        })
    }

    /// Whether anything may be done at or sent to this place on this day.
    #[must_use]
    pub fn names(&self, place: &str, today: CalendarDate) -> bool {
        let holds = |row: &Row| row.place == place && row.until.is_none_or(|last| today <= last);
        self.rows.iter().any(holds)
    }

    /// Every permit with an end, by a name that stays the same: class, use, place and last day.
    pub fn ending(&self) -> impl Iterator<Item = (String, CalendarDate)> {
        self.rows.iter().filter_map(|row| {
            let last = row.until?;
            let name = format!("{}:{}:{}:{last}", row.class, row.using, row.place);
            Some((name, last))
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use serde_json::json;

    use super::*;

    fn document(until: &str) -> Value {
        json!({"places": {}, "table": [
            {"class": "all", "use": "store", "place": "XT", "basis": "Law", "evidence": "L1"},
            {"class": "names", "use": "send", "place": "remittance", "basis": "Permit 17",
             "until": until, "evidence": "P17"},
        ]})
    }

    fn read(document: &Value) -> Result<Residency, ConfigFault> {
        Residency::read(std::iter::once(document))
    }

    // Verifies: SCR-162.
    #[test]
    fn what_has_no_row_is_refused_and_a_permit_ends_with_its_last_day() {
        let day = |text| CalendarDate::parse(text).unwrap();
        let table = read(&document("2028-12-31")).unwrap();
        let (last, after) = (day("2028-12-31"), day("2029-01-01"));
        assert!(table.allows("names", Use::Store, "XT", after));
        assert!(table.allows("names", Use::Send, "remittance", last));
        assert!(!table.allows("names", Use::Send, "remittance", after));
        assert!(table.names("remittance", last) && !table.names("remittance", after));
        for (class, using, place) in [
            ("names", Use::Copy, "XT"),
            ("names", Use::Store, "XQ"),
            ("phones", Use::Send, "remittance"),
        ] {
            assert!(!table.allows(class, using, place, last), "{class} {place}");
        }
        let none = Residency::default();
        assert!(!none.stated() && !none.allows("all", Use::Store, "XT", last));
    }

    // Verifies: SCR-163.
    #[test]
    fn every_permit_with_an_end_is_named_and_a_broken_row_is_a_fault() {
        let ending: Vec<_> = read(&document("2028-12-31")).unwrap().ending().collect();
        let name = "names:send:remittance:2028-12-31";
        assert_eq!(ending.len(), 1);
        assert_eq!(ending.first().unwrap().0, name);
        let unreadable = read(&document("2028-02-30")).unwrap();
        let today = CalendarDate::parse("2027-01-01").unwrap();
        assert!(!unreadable.allows("names", Use::Send, "remittance", today));
        assert!(!unreadable.names("remittance", today));
        let ended: Vec<_> = unreadable.ending().collect();
        assert_eq!(ended.first().unwrap().0, "names:send:remittance:1970-01-01");
        for (field, wrong) in [
            ("use", "sell"),
            ("basis", " "),
            ("evidence", ""),
            ("class", ""),
        ] {
            let mut broken = document("2028-12-31");
            *broken.pointer_mut(&format!("/table/1/{field}")).unwrap() = wrong.into();
            assert!(read(&broken).is_err(), "{field}");
        }
    }
}

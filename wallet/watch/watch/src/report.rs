// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The damage report (watch §4.10, recovery §3): written from what the watch holds, without any
//! knowledge of an attack. It names IDs and codes only, and it says which periods it cannot see.

use std::collections::BTreeMap;

use tokio_postgres::Transaction;
use tokio_postgres::types::ToSql;
use wallet_verify::roots::Signer;
use wallet_verify::{Archive, Fault};

use crate::verdict::Unseal;
use crate::{Watch, db};

/// What the report is about.
#[derive(Clone, Copy)]
pub enum About<'a> {
    /// A program.
    Part(&'a str),
    /// One instance, by its 32 digits.
    Instance(&'a str),
    /// A program file, by its digest.
    Build(&'a str),
    /// A key, as its use is recorded.
    Key(&'a str),
    /// A person of staff.
    Staff(&'a str),
    /// Everything in the range of time.
    Time,
}

/// A section of the report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    /// Since when.
    Time,
    /// What could be called and changed.
    Reach,
    /// What was called.
    Calls,
    /// Which rows were changed.
    Changes,
    /// Which movements.
    Money,
    /// Which keys were used.
    Keys,
    /// What was sent outside.
    Messages,
    /// Whom else it spoke to.
    Others,
    /// What the report cannot see.
    Missing,
}

/// How sure a line is (recovery §3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Certainty {
    /// Evidence is in the archive.
    Proven,
    /// It could have happened.
    Possible,
    /// It could not.
    Excluded,
}

/// One line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// The section.
    pub section: Section,
    /// How sure.
    pub certainty: Certainty,
    /// Codes and IDs.
    pub what: String,
}

/// The report.
pub struct Report {
    /// The lines by section.
    pub lines: Vec<Line>,
    /// The persons concerned by class of data (the purpose of the read, or `any`), as IDs, with
    /// how sure it is. Names are added in `people`.
    pub persons: BTreeMap<(String, Certainty), Vec<String>>,
    /// The last minute up to which every chain, root and verdict fits, in ms; nothing if that
    /// is not known.
    pub trusted_until: Option<u64>,
}

/// A silence longer than this is named: nothing can be said of it.
const HOUR: i64 = 3_600_000;

/// The records of the range; `{of}` is a fixed condition on `$1`.
const RECORDS: &str = "FROM watch.record WHERE received_at >= to_timestamp($2::bigint / 1000.0) \
    AND received_at < to_timestamp($3::bigint / 1000.0) AND {of}";

const PERSON: &str = "(s LIKE 'pty\\_%' OR s LIKE 'stf\\_%') \
    AND NOT EXISTS (SELECT 1 FROM watch.decoy d WHERE d.reference = s)";

struct Ask<'a> {
    value: &'a str,
    of: &'static str,
    from: i64,
    until: i64,
    /// Whether changes of the part are those of what is asked about.
    whole: bool,
}

impl Ask<'_> {
    fn sql(&self, select: &str, rest: &str) -> String {
        format!("{select} {} {rest}", RECORDS.replace("{of}", self.of))
    }

    fn values(&self) -> [&(dyn ToSql + Sync); 3] {
        [&self.value, &self.from, &self.until]
    }
}

struct Writing<'t> {
    tx: Transaction<'t>,
    report: Report,
}

impl Writing<'_> {
    fn line(&mut self, section: Section, certainty: Certainty, what: String) {
        self.report.lines.push(Line {
            section,
            certainty,
            what,
        });
    }

    /// Each row as one line: the words of its columns.
    async fn lines(
        &mut self,
        section: Section,
        certainty: Certainty,
        sql: &str,
        values: &[&(dyn ToSql + Sync)],
    ) -> Result<(), Fault> {
        for row in self.tx.query(sql, values).await.map_err(db)? {
            let words: Vec<&str> = (0..row.len()).map(|i| row.get(i)).collect();
            self.line(section, certainty, words.join(" "));
        }
        Ok(())
    }

    /// Calls, keys, messages, others and the first use, from the records of both sides.
    async fn told(&mut self, ask: &Ask<'_>) -> Result<Vec<String>, Fault> {
        use Certainty::Proven;
        let groups = [
            (
                Section::Calls,
                "SELECT kind, op, peer, count(*)::text",
                "AND kind IN ('call', 'denied') GROUP BY 1, 2, 3 ORDER BY 1, 2, 3",
            ),
            (
                Section::Keys,
                "SELECT op, count(*)::text",
                "AND kind = 'key' GROUP BY 1 ORDER BY 1",
            ),
            (
                Section::Messages,
                "SELECT op, peer, count(*)::text",
                "AND kind = 'outside' GROUP BY 1, 2 ORDER BY 1, 2",
            ),
            (
                Section::Others,
                "SELECT DISTINCT peer",
                "AND peer <> 'none' ORDER BY 1",
            ),
        ];
        for (section, select, rest) in groups {
            self.lines(section, Proven, &ask.sql(select, rest), &ask.values())
                .await?;
        }
        let first = ask.sql(
            "SELECT 'first_record ' || (floor(extract(epoch FROM min(received_at)) * 1000))::bigint::text",
            "HAVING count(*) > 0",
        );
        self.lines(Section::Time, Proven, &first, &ask.values())
            .await?;
        let parts = ask.sql("SELECT DISTINCT part", "ORDER BY 1");
        let rows = self.tx.query(&parts, &ask.values()).await.map_err(db)?;
        Ok(rows.iter().map(|r| r.get(0)).collect())
    }

    async fn reach(&mut self, parts: &[String]) -> Result<(), Fault> {
        let calls =
            "SELECT 'call', op, peer FROM watch.may_call WHERE caller = ANY ($1) ORDER BY 2, 3";
        self.lines(Section::Reach, Certainty::Possible, calls, &[&parts])
            .await?;
        let may = "SELECT 'change', table_name FROM watch.may_change GROUP BY table_name \
                   HAVING bool_or(part = ANY ($1)) = $2 ORDER BY 2";
        self.lines(Section::Reach, Certainty::Possible, may, &[&parts, &true])
            .await?;
        self.lines(Section::Reach, Certainty::Excluded, may, &[&parts, &false])
            .await
    }

    /// Changed rows and the movements among them; a row without a cause can be anybody's.
    async fn changed(&mut self, ask: &Ask<'_>, parts: &[String]) -> Result<(), Fault> {
        let own = if ask.whole {
            Certainty::Proven
        } else {
            Certainty::Possible
        };
        let range = "c.at >= to_timestamp($1::bigint / 1000.0) AND c.at < to_timestamp($2::bigint / 1000.0)";
        let values: [&(dyn ToSql + Sync); 3] = [&ask.from, &ask.until, &parts];
        let rows = format!(
            "SELECT c.part, c.table_name, c.kind, count(*)::text FROM watch.change_row c \
             WHERE {range} AND c.part = ANY ($3) GROUP BY 1, 2, 3 ORDER BY 1, 2, 3"
        );
        self.lines(Section::Changes, own, &rows, &values).await?;
        let uncaused = format!(
            "SELECT 'without_cause', c.table_name, c.kind, count(*)::text FROM watch.change_row c \
             WHERE {range} AND c.part IS NULL GROUP BY 2, 3 ORDER BY 2, 3"
        );
        self.lines(
            Section::Changes,
            Certainty::Possible,
            &uncaused,
            values.get(..2).ok_or(Fault::Form)?,
        )
        .await?;
        let money = format!(
            "SELECT DISTINCT 'movement', m.id::text, m.verdict FROM watch.change_row c \
             JOIN watch.movement m ON m.id = c.movement \
             WHERE {range} AND (c.part = ANY ($3) OR c.part IS NULL) ORDER BY 2"
        );
        self.lines(Section::Money, own, &money, &values).await
    }

    fn person(&mut self, class: &str, certainty: Certainty, id: String) {
        self.report
            .persons
            .entry((class.to_owned(), certainty))
            .or_default()
            .push(id);
    }

    /// Who was read, by the purpose of the read, and who could have been read: everybody else
    /// whom the watch knows.
    async fn persons(&mut self, ask: &Ask<'_>, parts: &[String]) -> Result<(), Fault> {
        let read = format!(
            "SELECT DISTINCT coalesce(purpose, 'any'), s {} AND kind = 'read' AND {PERSON} ORDER BY 1, 2",
            RECORDS
                .replace("{of}", ask.of)
                .replace("watch.record", "watch.record, unnest(subjects) AS s")
        );
        let mut seen = std::collections::BTreeSet::new();
        for row in self.tx.query(&read, &ask.values()).await.map_err(db)? {
            let id: String = row.get(1);
            seen.insert(id.clone());
            self.person(row.get(0), Certainty::Proven, id);
        }
        let unnamed = ask.sql(
            "SELECT 'subjects_not_named', sum(number)::text",
            "AND kind = 'read' HAVING sum(number) > 0",
        );
        self.lines(
            Section::Missing,
            Certainty::Possible,
            &unnamed,
            &ask.values(),
        )
        .await?;
        if parts.is_empty() {
            return Ok(());
        }
        let known = format!(
            "SELECT DISTINCT s FROM (SELECT owner AS s FROM watch.account \
             UNION SELECT party FROM watch.movement \
             UNION SELECT destination_party FROM watch.movement) AS known WHERE {PERSON} ORDER BY 1"
        );
        for row in self.tx.query(&known, &[]).await.map_err(db)? {
            let id: String = row.get(0);
            if !seen.contains(&id) {
                self.person("any", Certainty::Possible, id);
            }
        }
        Ok(())
    }

    /// Periods of which there is no record, chains that broke or fell silent, and databases
    /// whose changes did not arrive.
    async fn missing(&mut self, ask: &Ask<'_>, silent: i64) -> Result<(), Fault> {
        let gaps = format!(
            "SELECT 'no_records', a::text, b::text FROM (SELECT at AS a, lead(at) OVER (ORDER BY at) AS b \
             FROM (SELECT $2::bigint AS at UNION ALL SELECT $3::bigint UNION ALL \
             SELECT floor(extract(epoch FROM received_at) * 1000)::bigint {}) AS t) AS g \
             WHERE b - a > $4::bigint ORDER BY a",
            RECORDS.replace("{of}", ask.of)
        );
        let values: [&(dyn ToSql + Sync); 4] = [&ask.value, &ask.from, &ask.until, &HOUR];
        self.lines(Section::Missing, Certainty::Possible, &gaps, &values)
            .await?;
        let chains = "SELECT 'chain_ends', h.stream, floor(extract(epoch FROM h.heard_at) * 1000)::bigint::text \
            FROM watch.head h WHERE h.stream LIKE 'records.%' AND (EXISTS (SELECT 1 FROM watch.finding f \
            WHERE f.kind IN ('chain_broken', 'silent_part') AND (f.subject = h.stream OR f.subject = \
            'instance:' || split_part(h.stream, '.', 2) || '/' || split_part(h.stream, '.', 3))) \
            OR (h.marked_at < clock_timestamp() - $1::bigint * interval '1 ms' AND NOT EXISTS \
            (SELECT 1 FROM watch.record r WHERE r.stream = h.stream AND r.kind = 'stop'))) ORDER BY 2";
        self.lines(Section::Missing, Certainty::Possible, chains, &[&silent])
            .await?;
        let databases = "SELECT 'changes_end', stream, floor(extract(epoch FROM heard_at) * 1000)::bigint::text \
            FROM watch.head WHERE stream LIKE 'changes.%' AND (caught_up_at IS NULL \
            OR caught_up_at < clock_timestamp() - $1::bigint * interval '1 ms') ORDER BY 2";
        self.lines(Section::Missing, Certainty::Possible, databases, &[&silent])
            .await
    }

    /// The first deviations, and the last whole minute before them that a root covers.
    async fn trust(&mut self, proof_wait: i64) -> Result<(), Fault> {
        let found = "SELECT kind, floor(extract(epoch FROM min(found_at)) * 1000)::bigint::text \
                     FROM watch.finding GROUP BY kind ORDER BY 2, 1";
        self.lines(Section::Time, Certainty::Proven, found, &[])
            .await?;
        let sql = "SELECT floor(extract(epoch FROM (SELECT max(at) FROM watch.root)) * 1000)::bigint, \
            floor(extract(epoch FROM least( \
            (SELECT min(found_at) FROM watch.finding), \
            (SELECT min(arrived_at) FROM watch.movement WHERE verdict IN ('unproven', 'false') \
             OR (verdict = 'waiting' AND arrived_at < clock_timestamp() - $1::bigint * interval '1 ms')), \
            (SELECT min(heard_at) FROM watch.head WHERE stream LIKE 'changes.%' AND caught_up_at IS NULL) \
            )) * 1000)::bigint";
        let row = self.tx.query_one(sql, &[&proof_wait]).await.map_err(db)?;
        let (root, bad): (Option<i64>, Option<i64>) = (row.get(0), row.get(1));
        // Without a root nothing is witnessed.
        let last = root.map(|r| bad.map_or(r, |b| r.min(b.saturating_sub(1))));
        self.report.trusted_until = last
            .and_then(|l| u64::try_from(l).ok())
            .map(|l| l.saturating_sub(l % 60_000));
        Ok(())
    }
}

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    /// The damage report over a range of time in ms, from one view of the books (SAF-050).
    ///
    /// # Errors
    /// [`Fault::Form`] for a range that is none, [`Fault::Store`].
    pub async fn report(&self, about: About<'_>, from: u64, until: u64) -> Result<Report, Fault> {
        let (value, of) = match about {
            About::Part(name) => (name, "part = $1"),
            About::Instance(digits) => (digits, "instance = $1"),
            About::Build(digest) => (digest, "build = $1"),
            About::Key(name) => (name, "kind = 'key' AND op = $1"),
            About::Staff(id) => (id, "principal = $1"),
            About::Time => ("", "$1::text = ''"),
        };
        if from >= until {
            return Err(Fault::Form);
        }
        let ask = Ask {
            value,
            of,
            from: i64::try_from(from).map_err(|_| Fault::Form)?,
            until: i64::try_from(until).map_err(|_| Fault::Form)?,
            whole: matches!(about, About::Part(_) | About::Time),
        };
        let mut client = self.db.lock().await;
        let tx = client
            .build_transaction()
            .isolation_level(tokio_postgres::IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()
            .await
            .map_err(db)?;
        let report = Report {
            lines: Vec::new(),
            persons: BTreeMap::new(),
            trusted_until: None,
        };
        let mut writing = Writing { tx, report };
        let mut parts = writing.told(&ask).await?;
        if let About::Part(name) = about {
            // A part that told nothing could still do all that it may.
            if !parts.iter().any(|p| p == name) {
                parts.push(name.to_owned());
            }
        }
        writing.reach(&parts).await?;
        writing.changed(&ask, &parts).await?;
        writing.persons(&ask, &parts).await?;
        writing.missing(&ask, self.settings.silent_part).await?;
        writing.trust(self.settings.proof_wait).await?;
        writing.report.lines.sort_by_key(|l| l.section);
        Ok(writing.report)
    }
}

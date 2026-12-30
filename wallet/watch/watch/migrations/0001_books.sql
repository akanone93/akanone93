-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The database of the watch. The program signs in as wallet_watch: it may add, it may not
-- remove, and it may change only the columns named here.
CREATE SCHEMA watch;
GRANT USAGE ON SCHEMA watch TO wallet_watch;

CREATE TABLE watch.setting (name text PRIMARY KEY, value bigint NOT NULL CHECK (value >= 0));
INSERT INTO watch.setting VALUES ('inbound_single', 0), ('inbound_open', 0);

-- The databases of the cell, entered at the installation.
CREATE TABLE watch.source (database text PRIMARY KEY);

CREATE TABLE watch.head (
    stream text PRIMARY KEY,
    seq bigint NOT NULL,
    hash bytea NOT NULL,
    end_lsn bigint NOT NULL DEFAULT 0,
    heard_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    caught_up_at timestamptz
);

-- A head only moves on: a chain cannot be wound back.
CREATE FUNCTION watch.head_moves_on() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.seq < OLD.seq OR NEW.end_lsn < OLD.end_lsn OR (NEW.seq = OLD.seq AND NEW.hash <> OLD.hash)
    THEN RAISE EXCEPTION 'a chain does not go back' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER head_moves_on BEFORE UPDATE ON watch.head
    FOR EACH ROW EXECUTE FUNCTION watch.head_moves_on();

CREATE TABLE watch.account (id uuid PRIMARY KEY, owner text, currency text NOT NULL);
CREATE TABLE watch.account_name (hash bytea NOT NULL, account uuid NOT NULL, PRIMARY KEY (hash, account));
CREATE TABLE watch.movement (
    id uuid PRIMARY KEY,
    type text NOT NULL,
    party text NOT NULL,
    source uuid NOT NULL,
    destination uuid NOT NULL,
    destination_party text NOT NULL,
    currency text NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    total bigint NOT NULL CHECK (total >= amount),
    created_ms bigint NOT NULL,
    verdict text NOT NULL DEFAULT 'waiting' CHECK (verdict IN ('waiting', 'proven', 'unproven', 'false')),
    connector text,
    confirmed boolean NOT NULL DEFAULT false,
    arrived bigserial,
    arrived_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX movement_waiting ON watch.movement (arrived) WHERE verdict = 'waiting';
CREATE INDEX movement_inbound ON watch.movement (connector, arrived) WHERE connector IS NOT NULL;

-- A verdict that found a lie stays, and a proven movement stays proven.
CREATE FUNCTION watch.verdict_stays() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF OLD.verdict IN ('proven', 'false') AND NEW.verdict <> OLD.verdict AND NEW.verdict <> 'false'
    THEN RAISE EXCEPTION 'a verdict is not taken back' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER verdict_stays BEFORE UPDATE ON watch.movement
    FOR EACH ROW EXECUTE FUNCTION watch.verdict_stays();

CREATE TABLE watch.journal (id uuid PRIMARY KEY, movement uuid NOT NULL, reverses uuid);
CREATE INDEX journal_movement ON watch.journal (movement);
CREATE TABLE watch.line (
    journal uuid NOT NULL,
    line_no integer NOT NULL,
    account uuid NOT NULL,
    side text NOT NULL CHECK (side IN ('debit', 'credit')),
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL,
    account_seq bigint,
    PRIMARY KEY (journal, line_no),
    UNIQUE (account, account_seq)
);
CREATE INDEX line_account ON watch.line (account);
CREATE TABLE watch.hold (id uuid PRIMARY KEY, account uuid NOT NULL, open bigint NOT NULL CHECK (open >= 0));
CREATE INDEX hold_account ON watch.hold (account);
CREATE TABLE watch.proof (movement uuid PRIMARY KEY, sealed bytea NOT NULL);
CREATE TABLE watch.person_key (party text NOT NULL, public bytea NOT NULL, PRIMARY KEY (party, public));
-- One confirmation or outside reference counts for one movement (SAF-010 check 3).
CREATE TABLE watch.used_reference (reference text PRIMARY KEY, movement uuid NOT NULL);
CREATE TABLE watch.original (
    connector text NOT NULL, external_ref text NOT NULL,
    amount bigint NOT NULL, currency text NOT NULL, to_hash bytea NOT NULL,
    PRIMARY KEY (connector, external_ref)
);
CREATE TABLE watch.permit (n bigint PRIMARY KEY CHECK (n >= 1), movement uuid NOT NULL);
-- Numbers of covers and roots, taken in the transaction that uses them: no gaps.
CREATE TABLE watch.counter (name text PRIMARY KEY, n bigint NOT NULL);
INSERT INTO watch.counter VALUES ('cover', 0);
CREATE TABLE watch.root (n bigint PRIMARY KEY, hash bytea NOT NULL);

-- The second bookkeeping (SAF-012, SAF-015). Debits and holds count at once, whatever the
-- verdict. A credit counts only when proven, and inbound money without the word of the bank
-- only up to the two limits.
CREATE VIEW watch.counted AS
    SELECT m.id,
           m.verdict = 'proven' AND (m.connector IS NULL OR m.confirmed OR (
               m.amount <= (SELECT value FROM watch.setting WHERE name = 'inbound_single')
               AND (SELECT sum(o.amount) FROM watch.movement o
                    WHERE o.connector = m.connector AND NOT o.confirmed AND o.verdict = 'proven'
                      AND o.arrived <= m.arrived)
                   < (SELECT value FROM watch.setting WHERE name = 'inbound_open'))) AS counts
    FROM watch.movement m;

CREATE VIEW watch.account_view AS
    SELECT a.id AS account, a.owner, a.currency,
           coalesce(l.booked, 0)::bigint AS booked,
           greatest(coalesce(l.proven, 0) - coalesce(h.open, 0), 0)::bigint AS available,
           coalesce(l.last_seq, 0)::bigint AS last_seq
    FROM watch.account a
    LEFT JOIN LATERAL (
        SELECT sum(CASE l.side WHEN 'credit' THEN l.amount ELSE -l.amount END) AS booked,
               sum(CASE WHEN l.side = 'debit' THEN -l.amount WHEN c.counts THEN l.amount ELSE 0 END) AS proven,
               max(l.account_seq) AS last_seq
        FROM watch.line l
        LEFT JOIN watch.journal j ON j.id = l.journal
        LEFT JOIN watch.counted c ON c.id = j.movement
        WHERE l.account = a.id) l ON true
    LEFT JOIN LATERAL (SELECT sum(open) AS open FROM watch.hold h WHERE h.account = a.id) h ON true;

GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA watch TO wallet_watch;
GRANT SELECT ON watch.counted, watch.account_view TO wallet_watch;
REVOKE INSERT ON watch.setting, watch.counted, watch.account_view, watch.person_key, watch.source FROM wallet_watch;
GRANT UPDATE (seq, hash, end_lsn, heard_at, caught_up_at) ON watch.head TO wallet_watch;
GRANT UPDATE (verdict, connector, confirmed) ON watch.movement TO wallet_watch;
GRANT UPDATE (open) ON watch.hold TO wallet_watch;
REVOKE INSERT ON watch.counter FROM wallet_watch;
GRANT UPDATE (n) ON watch.counter TO wallet_watch;
GRANT USAGE ON ALL SEQUENCES IN SCHEMA watch TO wallet_watch;

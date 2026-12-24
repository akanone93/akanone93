-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Schema and roles. Each table that follows is registered with kit.keep, which
-- gives the rights of the roles; rules that protect money are constraints here.

SELECT kit.add_module('risk');
SELECT kit.add_part('risk', '{risk}', '{}');

-- One answer for each key of a caller and an operation.
CREATE TABLE risk.request (
    cause_id uuid NOT NULL,
    caller text NOT NULL, operation text NOT NULL, key uuid NOT NULL,
    content text NOT NULL, answer text NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('risk.request', 'history');

CREATE FUNCTION risk.take_key(
    p_caller text, p_operation text, p_key uuid, p_content text,
    OUT outcome text, OUT first_answer text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found risk.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7371, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM risk.request AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content = p_content THEN 'SAME' ELSE 'KEY_REUSED' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END;
$$;

-- Acts of one party, device or owner are decided one after the other (RSK-013).
-- The order of the locks is that of the numbers, so two never wait for each other.
CREATE FUNCTION risk.lock_subjects(p_subjects text[]) RETURNS integer
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    h integer;
    n integer := 0;
BEGIN
    FOR h IN SELECT DISTINCT hashtext(s) FROM unnest(p_subjects) AS s ORDER BY 1 LOOP
        PERFORM pg_advisory_xact_lock(7372, h);
        n := n + 1;
    END LOOP;
    RETURN n;
END;
$$;

-- A stored decision is only added (RSK-004).
CREATE TABLE risk.decision (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    kind text NOT NULL,
    subject text NOT NULL,
    party text,
    decision text NOT NULL CHECK (decision IN ('allow', 'challenge', 'hold', 'refuse')),
    reason_code text NOT NULL,
    record text NOT NULL,
    at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
CREATE INDEX decision_subject ON risk.decision (subject);
CREATE INDEX decision_party ON risk.decision (party, at);
SELECT kit.keep('risk.decision', 'history');

CREATE TABLE risk.protection (
    cause_id uuid NOT NULL,
    party text PRIMARY KEY,
    stopped boolean NOT NULL DEFAULT false,
    trusted text CHECK (trusted <> party),
    trusted_above bigint CHECK (trusted_above >= 0),
    trusted_also text[] NOT NULL DEFAULT '{}',
    first_payment text NOT NULL DEFAULT 'at_once'
        CHECK (first_payment IN ('at_once', 'wait', 'off')),
    wait_seconds bigint NOT NULL DEFAULT 0 CHECK (wait_seconds >= 0)
);
SELECT kit.keep('risk.protection', 'state');

CREATE TABLE risk.warning_answer (
    cause_id uuid NOT NULL,
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    party text NOT NULL, quote text NOT NULL, warning text NOT NULL,
    answer text NOT NULL CHECK (answer IN ('stopped', 'told_by_someone', 'goes_on')),
    at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
CREATE INDEX warning_answer_quote ON risk.warning_answer (party, quote, warning, id);
SELECT kit.keep('risk.warning_answer', 'history');

-- Evidence for less protection counts once, so it cannot be played again.
CREATE TABLE risk.used_evidence (
    cause_id uuid NOT NULL,
    digest text PRIMARY KEY
);
SELECT kit.keep('risk.used_evidence', 'history');

-- Signals: entries are only added; an act is taken out by the opposite sign.
CREATE TABLE risk.signal_entry (
    cause_id uuid NOT NULL,
    source text NOT NULL, code text NOT NULL, key text NOT NULL,
    at timestamptz NOT NULL,
    sign smallint NOT NULL CHECK (sign IN (-1, 1)),
    amount bigint NOT NULL CHECK (amount >= 0),
    value text NOT NULL DEFAULT '',
    PRIMARY KEY (source, code, key, sign)
);
CREATE INDEX signal_entry_signal ON risk.signal_entry (code, key, at);
SELECT kit.keep('risk.signal_entry', 'history');

-- Entries that are not yet in a bucket, and the buckets of 1 min, 15 min and 1 day.
CREATE TABLE risk.pending (
    cause_id uuid NOT NULL,
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    code text NOT NULL, key text NOT NULL, at timestamptz NOT NULL,
    n bigint NOT NULL, amount bigint NOT NULL, value text NOT NULL
);
CREATE INDEX pending_signal ON risk.pending (code, key, at);
CREATE INDEX pending_age ON risk.pending (at);
SELECT kit.keep('risk.pending', 'passing');

CREATE TABLE risk.bucket (
    cause_id uuid NOT NULL,
    code text NOT NULL, key text NOT NULL, grain integer NOT NULL, start timestamptz NOT NULL,
    value text NOT NULL, n bigint NOT NULL, amount bigint NOT NULL,
    PRIMARY KEY (code, key, grain, start, value)
);
SELECT kit.keep('risk.bucket', 'state');

CREATE FUNCTION risk.bucket_start(p_at timestamptz, p_grain integer, p_zone integer)
RETURNS timestamptz LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT to_timestamp(floor((extract(epoch FROM p_at) + p_zone) / p_grain) * p_grain - p_zone);
$$;

-- Adds one entry. A repeat adds nothing (SAME); the same source with another
-- amount or value is refused (CHANGED), so a small first ask cannot hide a large one.
CREATE FUNCTION risk.add_entry(
    p_source text, p_code text, p_key text, p_at timestamptz, p_amount bigint, p_value text
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO risk.signal_entry (source, code, key, at, sign, amount, value)
    VALUES (p_source, p_code, p_key, p_at, 1, p_amount, p_value)
    ON CONFLICT DO NOTHING;
    IF FOUND THEN
        INSERT INTO risk.pending (code, key, at, n, amount, value)
        VALUES (p_code, p_key, p_at, 1, p_amount, p_value);
        RETURN 'ADDED';
    END IF;
    IF EXISTS (SELECT 1 FROM risk.signal_entry AS e
        WHERE e.source = p_source AND e.code = p_code AND e.key = p_key AND e.sign = 1
            AND e.amount = p_amount AND e.value = p_value) THEN
        RETURN 'SAME';
    END IF;
    RETURN 'CHANGED';
END;
$$;

-- A movement that failed or was refused, cancelled or expired leaves the signals.
CREATE FUNCTION risk.take_out(p_source text) RETURNS bigint
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH gone AS (
        INSERT INTO risk.signal_entry (source, code, key, at, sign, amount, value)
        SELECT e.source, e.code, e.key, e.at, -1, e.amount, e.value
        FROM risk.signal_entry AS e WHERE e.source = p_source AND e.sign = 1
        ON CONFLICT DO NOTHING
        RETURNING code, key, at, amount, value
    ), noted AS (
        INSERT INTO risk.pending (code, key, at, n, amount, value)
        SELECT g.code, g.key, g.at, -1, -g.amount, g.value FROM gone AS g
        RETURNING 1
    )
    SELECT count(*) FROM noted;
$$;

-- Moves entries of closed buckets into the buckets, in the background.
CREATE FUNCTION risk.fold(p_before timestamptz, p_zone integer, p_limit integer) RETURNS bigint
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH taken AS (
        DELETE FROM risk.pending WHERE id IN (
            SELECT p.id FROM risk.pending AS p WHERE p.at < p_before
            ORDER BY p.at LIMIT p_limit FOR UPDATE SKIP LOCKED)
        RETURNING code, key, at, n, amount, value
    ), added AS (
        INSERT INTO risk.bucket AS b (code, key, grain, start, value, n, amount)
        SELECT t.code, t.key, g.grain, risk.bucket_start(t.at, g.grain, p_zone), t.value,
            sum(t.n), sum(t.amount)
        FROM taken AS t CROSS JOIN (VALUES (60), (900), (86400)) AS g (grain)
        GROUP BY 1, 2, 3, 4, 5
        ORDER BY 1, 2, 3, 4, 5
        ON CONFLICT (code, key, grain, start, value)
        DO UPDATE SET n = b.n + excluded.n, amount = b.amount + excluded.amount
        RETURNING 1
    )
    SELECT count(*) FROM taken;
$$;

-- The values of signals at one moment, in one statement. A window is its bucket
-- of the moment and every earlier one that ends after the moment less the window.
CREATE FUNCTION risk.signal_values(
    p_codes text[], p_keys text[], p_windows bigint[], p_measures text[],
    p_at timestamptz, p_zone integer, p_most integer
) RETURNS TABLE (place integer, value bigint)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH asked AS (
        SELECT a.place::integer AS place, a.code, a.key, a.measure,
            CASE WHEN a.seconds <= 3600 THEN 60 WHEN a.seconds <= 86400 THEN 900
                ELSE 86400 END AS grain,
            coalesce(p_at, transaction_timestamp()) AS at, a.seconds
        FROM unnest(p_codes, p_keys, p_windows, p_measures)
            WITH ORDINALITY AS a (code, key, seconds, measure, place)
    ), bounds AS (
        SELECT q.*,
            risk.bucket_start(q.at - make_interval(secs => q.seconds), q.grain, p_zone) AS low,
            risk.bucket_start(q.at, q.grain, p_zone) + make_interval(secs => q.grain) AS high
        FROM asked AS q
    )
    SELECT b.place,
        CASE b.measure
            WHEN 'count' THEN greatest(coalesce(sum(r.n), 0), 0)
            WHEN 'sum' THEN least(greatest(coalesce(sum(r.amount), 0), 0), 9223372036854775807)
            ELSE (SELECT count(*) FROM (
                SELECT u.value FROM (
                    SELECT k.value, k.n FROM risk.bucket AS k
                    WHERE k.code = b.code AND k.key = b.key AND k.grain = b.grain
                        AND k.start >= b.low AND k.start < b.high
                    UNION ALL
                    SELECT p.value, p.n FROM risk.pending AS p
                    WHERE p.code = b.code AND p.key = b.key
                        AND p.at >= b.low AND p.at < b.high
                ) AS u GROUP BY u.value HAVING sum(u.n) > 0 LIMIT p_most
            ) AS d)
        END::bigint
    FROM bounds AS b
    LEFT JOIN LATERAL (
        SELECT k.n, k.amount FROM risk.bucket AS k
        WHERE k.code = b.code AND k.key = b.key AND k.grain = b.grain
            AND k.start >= b.low AND k.start < b.high
        UNION ALL
        SELECT p.n, p.amount FROM risk.pending AS p
        WHERE p.code = b.code AND p.key = b.key AND p.at >= b.low AND p.at < b.high
    ) AS r ON true
    GROUP BY b.place, b.code, b.key, b.grain, b.low, b.high, b.measure;
$$;

-- What the module knows about a party, a device or a pair, from events.
CREATE TABLE risk.mark (
    cause_id uuid NOT NULL,
    subject text NOT NULL, name text NOT NULL,
    at timestamptz NOT NULL, detail text NOT NULL DEFAULT '',
    PRIMARY KEY (subject, name)
);
SELECT kit.keep('risk.mark', 'state');

-- The first time stays for what began once, the latest for what happens again.
CREATE FUNCTION risk.set_mark(
    p_subject text, p_name text, p_at timestamptz, p_detail text, p_first boolean
) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO risk.mark AS m (subject, name, at, detail)
    VALUES (p_subject, p_name, p_at, p_detail)
    ON CONFLICT (subject, name) DO UPDATE SET at = excluded.at, detail = excluded.detail
    WHERE (p_first AND excluded.at < m.at) OR (NOT p_first AND excluded.at > m.at);
$$;

-- Up to which moment the events of other modules have been processed (RSK-015).
CREATE TABLE risk.feed (
    cause_id uuid NOT NULL,
    one boolean PRIMARY KEY DEFAULT true CHECK (one),
    up_to timestamptz NOT NULL
);
SELECT kit.keep('risk.feed', 'state');

-- Lists (risk.md 3.4). The database holds the two persons and the end.
CREATE TABLE risk.list_entry (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    list text NOT NULL CHECK (list IN ('block', 'allow', 'watch')),
    subject_kind text NOT NULL
        CHECK (subject_kind IN ('party', 'account', 'device', 'outlet', 'region')),
    subject text NOT NULL CHECK (subject <> ''),
    exempts text[] NOT NULL DEFAULT '{}',
    amount_max bigint CHECK (amount_max >= 0),
    currency text,
    state text NOT NULL CHECK (state IN ('proposed', 'provisional', 'active', 'ended')),
    reason_code text NOT NULL CHECK (reason_code <> ''),
    note_ref text,
    owner text NOT NULL CHECK (owner <> ''),
    confirmed_by text CHECK (confirmed_by <> owner),
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    confirm_by timestamptz NOT NULL,
    starts_at timestamptz NOT NULL,
    expires_at timestamptz NOT NULL,
    CHECK (expires_at > starts_at),
    CHECK (expires_at <= starts_at + interval '1825 days'),
    CHECK (list <> 'allow' OR (expires_at <= starts_at + interval '365 days'
        AND cardinality(exempts) > 0 AND amount_max IS NOT NULL AND currency IS NOT NULL)),
    CHECK (confirm_by <= created_at + interval '7 days'),
    CHECK (state <> 'active' OR confirmed_by IS NOT NULL),
    CHECK (state <> 'provisional' OR list <> 'allow'),
    CHECK (state <> 'proposed' OR list = 'allow')
);
CREATE INDEX list_entry_subject ON risk.list_entry (subject, subject_kind) WHERE state <> 'ended';
CREATE INDEX list_entry_found ON risk.list_entry (subject, id);
CREATE INDEX list_entry_owner ON risk.list_entry (owner, id);
CREATE INDEX list_entry_list ON risk.list_entry (list, id);
SELECT kit.keep('risk.list_entry', 'state');

CREATE FUNCTION risk.guard_list_entry() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state NOT IN ('proposed', 'provisional') OR NEW.confirmed_by IS NOT NULL THEN
            RAISE EXCEPTION 'an entry begins with one person' USING ERRCODE = 'WC003';
        END IF;
        NEW.created_at := transaction_timestamp();
    ELSIF (NEW.id, NEW.list, NEW.subject_kind, NEW.subject, NEW.exempts, NEW.amount_max,
            NEW.currency, NEW.owner, NEW.created_at, NEW.confirm_by, NEW.starts_at,
            NEW.expires_at, NEW.reason_code, NEW.note_ref)
        IS DISTINCT FROM (OLD.id, OLD.list, OLD.subject_kind, OLD.subject, OLD.exempts,
            OLD.amount_max, OLD.currency, OLD.owner, OLD.created_at, OLD.confirm_by,
            OLD.starts_at, OLD.expires_at, OLD.reason_code, OLD.note_ref)
        OR OLD.state = 'ended'
        OR NOT (NEW.state = 'ended' AND NEW.confirmed_by IS NOT DISTINCT FROM OLD.confirmed_by
            OR NEW.state = 'active' AND OLD.state IN ('proposed', 'provisional')
                AND OLD.confirm_by > transaction_timestamp())
    THEN
        RAISE EXCEPTION 'change of a list entry not allowed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON risk.list_entry
    FOR EACH ROW EXECUTE FUNCTION risk.guard_list_entry();

-- The entries that have an effect now, for any of these subjects. After the end,
-- or unconfirmed after its time, an entry has none, whatever its state says.
CREATE FUNCTION risk.entries_in_effect(p_kinds text[], p_subjects text[])
RETURNS TABLE (id uuid, list text, subject text, exempts text[], amount_max bigint, currency text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT e.id, e.list, e.subject, e.exempts, e.amount_max, e.currency
    FROM unnest(p_kinds, p_subjects) AS a (kind, subject)
    JOIN risk.list_entry AS e ON e.subject = a.subject AND e.subject_kind = a.kind
    WHERE e.state <> 'ended'
        AND e.starts_at <= transaction_timestamp() AND e.expires_at > transaction_timestamp()
        AND (e.state = 'active'
            OR e.state = 'provisional' AND e.confirm_by > transaction_timestamp())
    ORDER BY e.id;
$$;

GRANT EXECUTE ON FUNCTION risk.take_key(text, text, uuid, text), risk.lock_subjects(text[]),
    risk.bucket_start(timestamptz, integer, integer),
    risk.add_entry(text, text, text, timestamptz, bigint, text), risk.take_out(text),
    risk.fold(timestamptz, integer, integer),
    risk.signal_values(text[], text[], bigint[], text[], timestamptz, integer, integer),
    risk.set_mark(text, text, timestamptz, text, boolean),
    risk.entries_in_effect(text[], text[])
TO risk_write;
GRANT EXECUTE ON FUNCTION risk.bucket_start(timestamptz, integer, integer),
    risk.signal_values(text[], text[], bigint[], text[], timestamptz, integer, integer),
    risk.entries_in_effect(text[], text[])
TO risk_read;

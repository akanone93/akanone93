-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- What a decision saw, so that a trial can ask the same again (RSK-030).
ALTER TABLE risk.decision ADD COLUMN facts text NOT NULL DEFAULT '{}';
ALTER TABLE risk.decision ADD COLUMN rules text[] NOT NULL DEFAULT '{}';
ALTER TABLE risk.decision ADD COLUMN silent text[] NOT NULL DEFAULT '{}';
CREATE INDEX decision_at ON risk.decision (at, id);

-- What a case, a report or a dispute said about a decision later.
CREATE TABLE risk.result (
    cause_id uuid NOT NULL,
    decision_id uuid PRIMARY KEY REFERENCES risk.decision (id),
    result text NOT NULL CHECK (result IN ('confirmed', 'false', 'unclear', 'missed'))
);
SELECT kit.keep('risk.result', 'state');

CREATE TABLE risk.trial (
    cause_id uuid NOT NULL,
    content_hash text PRIMARY KEY,
    result text NOT NULL,
    at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
SELECT kit.keep('risk.trial', 'history');

CREATE TABLE risk.silent_run (
    cause_id uuid NOT NULL,
    version_id uuid PRIMARY KEY,
    content_hash text NOT NULL,
    rules text NOT NULL,
    mandatory text NOT NULL,
    state text NOT NULL DEFAULT 'running' CHECK (state IN ('running', 'ended')),
    started_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    ready_at timestamptz NOT NULL,
    delivered boolean NOT NULL DEFAULT false,
    CHECK (ready_at >= started_at + interval '1 day')
);
CREATE INDEX silent_run_content ON risk.silent_run (content_hash);
CREATE INDEX silent_run_running ON risk.silent_run (version_id) WHERE state = 'running';
SELECT kit.keep('risk.silent_run', 'state');

CREATE FUNCTION risk.guard_silent_run() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        NEW.started_at := transaction_timestamp();
        IF NEW.state <> 'running' OR NEW.delivered THEN
            RAISE EXCEPTION 'a silent run begins running' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (NEW.version_id, NEW.content_hash, NEW.rules, NEW.mandatory, NEW.started_at,
            NEW.ready_at)
        IS DISTINCT FROM (OLD.version_id, OLD.content_hash, OLD.rules, OLD.mandatory,
            OLD.started_at, OLD.ready_at)
        OR OLD.state = 'ended' AND NEW.state <> 'ended'
    THEN
        RAISE EXCEPTION 'change of a silent run not allowed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON risk.silent_run
    FOR EACH ROW EXECUTE FUNCTION risk.guard_silent_run();

-- The releases that acted. Two signers, neither of them the author (RSK-032).
CREATE TABLE risk.release (
    cause_id uuid NOT NULL,
    version bigint PRIMARY KEY CHECK (version > 0),
    content_hash text NOT NULL,
    rules text NOT NULL,
    mandatory text NOT NULL,
    author text NOT NULL CHECK (author <> ''),
    first_signer text NOT NULL, first_signature bytea NOT NULL,
    second_signer text NOT NULL, second_signature bytea NOT NULL,
    basis text NOT NULL CHECK (basis IN ('tried', 'rollback', 'urgent')),
    reason text NOT NULL DEFAULT '',
    adopted_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    CHECK (first_signer <> second_signer),
    CHECK (author NOT IN (first_signer, second_signer)),
    CHECK (basis <> 'urgent' OR reason <> '')
);
CREATE INDEX release_content ON risk.release (content_hash);
SELECT kit.keep('risk.release', 'history');

CREATE FUNCTION risk.guard_release() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7373, 0);
    NEW.adopted_at := transaction_timestamp();
    IF EXISTS (SELECT 1 FROM risk.release AS r WHERE r.version >= NEW.version)
        OR NEW.basis = 'tried' AND NOT EXISTS (SELECT 1 FROM risk.silent_run AS s
            WHERE s.content_hash = NEW.content_hash AND s.state = 'running'
                AND s.ready_at <= transaction_timestamp())
        OR NEW.basis = 'rollback' AND NOT EXISTS (SELECT 1 FROM risk.release AS r
            WHERE r.content_hash = NEW.content_hash)
    THEN
        RAISE EXCEPTION 'the release is not ready' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON risk.release
    FOR EACH ROW EXECUTE FUNCTION risk.guard_release();

-- Shares of acts that were not allowed: the last 15 minutes against the 7 days before,
-- and the rules behind the recent ones (RSK-035).
CREATE FUNCTION risk.surge(p_factor_tenths integer) RETURNS text[]
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH recent AS (
        SELECT d.decision, d.rules FROM risk.decision AS d
        WHERE d.at > transaction_timestamp() - interval '15 minutes'
    ), now_share AS (
        SELECT count(*) AS n, count(*) FILTER (WHERE decision <> 'allow') AS bad FROM recent
    ), base AS (
        SELECT count(*) AS n, count(*) FILTER (WHERE d.decision <> 'allow') AS bad
        FROM risk.decision AS d
        WHERE d.at > transaction_timestamp() - interval '7 days'
            AND d.at <= transaction_timestamp() - interval '15 minutes'
    )
    SELECT CASE WHEN s.bad > 0
        AND s.bad::numeric * greatest(b.n, 1) * 10 > p_factor_tenths::numeric * b.bad * s.n
        THEN ARRAY(SELECT u.rule FROM recent AS r CROSS JOIN unnest(r.rules) AS u (rule)
            GROUP BY u.rule ORDER BY count(*) DESC, u.rule LIMIT 10)
    END
    FROM now_share AS s, base AS b;
$$;

GRANT EXECUTE ON FUNCTION risk.surge(integer) TO risk_write, risk_read;

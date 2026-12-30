-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Mini apps and their versions (MKT-010 to MKT-022). What was reviewed cannot change; a
-- rollout only grows and only after its time; a restart needs two staff members who did not stop.

CREATE TABLE market.mini_app (
    id text PRIMARY KEY CHECK (id ~ '^mna_[0-9a-hjkmnp-tv-z]{26}$'),
    partner_id text NOT NULL REFERENCES market.partner (id),
    kind text NOT NULL CHECK (kind IN ('plugin', 'web')),
    stoppers text[] NOT NULL DEFAULT '{}',
    stop_reason text CHECK (stop_reason ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    resumed_by text,
    resumed_second text,
    resumed_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', transaction_timestamp()),
    cause_id uuid NOT NULL
);
CREATE INDEX mini_app_partner ON market.mini_app (partner_id);
SELECT kit.keep('market.mini_app', 'state');

CREATE FUNCTION market.guard_mini_app() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF cardinality(NEW.stoppers) > 0 OR NEW.resumed_at IS NOT NULL THEN
            RAISE EXCEPTION 'a mini app begins running' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id <> OLD.id OR NEW.partner_id <> OLD.partner_id OR NEW.kind <> OLD.kind THEN
        RAISE EXCEPTION 'owner and kind stay' USING ERRCODE = 'WC003';
    END IF;
    IF cardinality(OLD.stoppers) > 0 AND cardinality(NEW.stoppers) = 0 THEN
        IF NOT market.two_staff(NEW.resumed_by, NEW.resumed_second)
            OR NEW.resumed_by = ANY (OLD.stoppers) OR NEW.resumed_second = ANY (OLD.stoppers)
            OR NEW.resumed_at IS DISTINCT FROM date_trunc('milliseconds', transaction_timestamp())
        THEN
            RAISE EXCEPTION 'a restart needs two others' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NOT NEW.stoppers @> OLD.stoppers THEN
        RAISE EXCEPTION 'who stopped stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON market.mini_app
    FOR EACH ROW EXECUTE FUNCTION market.guard_mini_app();
ALTER TABLE market.mini_app ENABLE ALWAYS TRIGGER guard;

CREATE TABLE market.version (
    mini_app_id text NOT NULL REFERENCES market.mini_app (id),
    number integer NOT NULL CHECK (number > 0),
    revision integer NOT NULL CHECK (revision > 0),
    state text NOT NULL CHECK (state IN
        ('draft', 'submitted', 'testing', 'approved', 'rolling_out', 'live', 'stopped', 'retired')),
    artifact text NOT NULL CHECK (artifact ~ '^[0-9a-f]{64}$'),
    scopes text[] NOT NULL CHECK (scopes <@ ARRAY['name', 'phone', 'email', 'age_over_18',
        'address', 'level']),
    capabilities text[] NOT NULL CHECK (cardinality(capabilities) <= 20),
    -- Origins with https, a host name of lower-case ASCII labels and nothing else.
    addresses text[] NOT NULL CHECK (cardinality(addresses) <= 20 AND (cardinality(addresses) = 0
        OR array_to_string(addresses, ' ') ~
            '^(https://([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z]{2,63}( |$))+$')),
    age_limit integer NOT NULL CHECK (age_limit BETWEEN 0 AND 120),
    categories text[] NOT NULL CHECK (cardinality(categories) <= 10),
    opening_hours text NOT NULL CHECK (length(opening_hours) <= 2000),
    link text CHECK (link ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    submitted_by text CHECK (submitted_by ~ '^pty_'),
    checks text[] NOT NULL DEFAULT '{}',
    reviewer text CHECK (reviewer ~ '^stf_'),
    second_reviewer text CHECK (second_reviewer ~ '^stf_'),
    checklist text[] NOT NULL DEFAULT '{}',
    reason_codes text[] NOT NULL DEFAULT '{}',
    rollout_share integer NOT NULL DEFAULT 0 CHECK (rollout_share BETWEEN 0 AND 1000000),
    rollout_steps integer[],
    step_seconds integer CHECK (step_seconds BETWEEN 3600 AND 1209600),
    step_since timestamptz,
    stoppers text[] NOT NULL DEFAULT '{}',
    stopped_with_app boolean NOT NULL DEFAULT false,
    resumed_by text,
    resumed_second text,
    cause_id uuid NOT NULL,
    PRIMARY KEY (mini_app_id, number),
    CONSTRAINT version_reviewed CHECK (
        state NOT IN ('approved', 'rolling_out', 'live', 'stopped')
        OR (market.two_staff(reviewer, second_reviewer) AND submitted_by IS NOT NULL
            AND checks @> ARRAY['signature', 'address_list', 'forbidden_calls', 'size',
                'performance', 'accessibility']
            AND checklist @> ARRAY['security:pass', 'privacy:pass', 'texts:pass', 'prices:pass',
                'accessibility:pass', 'content:pass', 'performance:pass', 'age:pass'])),
    CONSTRAINT version_rolled CHECK (state NOT IN ('rolling_out', 'live', 'stopped')
        OR (rollout_share > 0 AND rollout_steps IS NOT NULL AND step_seconds IS NOT NULL
            AND step_since IS NOT NULL)),
    CONSTRAINT version_live CHECK (state <> 'live' OR rollout_share = 1000000),
    CONSTRAINT version_stopped CHECK ((state = 'stopped') = (cardinality(stoppers) > 0)
        OR state = 'retired')
);
-- The digest of one version that was sent in is that of no other.
CREATE UNIQUE INDEX version_artifact ON market.version (artifact) WHERE state <> 'draft';
CREATE UNIQUE INDEX version_in_work ON market.version (mini_app_id)
    WHERE state IN ('draft', 'submitted', 'testing');
CREATE UNIQUE INDEX version_one_live ON market.version (mini_app_id) WHERE state = 'live';
CREATE UNIQUE INDEX version_one_rollout ON market.version (mini_app_id)
    WHERE state = 'rolling_out' AND rollout_share < 1000000;
CREATE INDEX version_state ON market.version (state, step_since);
SELECT kit.keep('market.version', 'state');
GRANT EXECUTE ON FUNCTION market.two_staff(text, text) TO market_write;

CREATE FUNCTION market.guard_version() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    now_ms timestamptz := date_trunc('milliseconds', transaction_timestamp());
    place integer;
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'draft' OR NEW.rollout_share <> 0 OR cardinality(NEW.checklist) > 0
            OR num_nonnulls(NEW.reviewer, NEW.second_reviewer, NEW.rollout_steps) > 0 THEN
            RAISE EXCEPTION 'a version begins as a draft' USING ERRCODE = 'WC003';
        END IF;
    ELSE
        IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('draft', 'submitted'),
            ('submitted', 'testing'), ('testing', 'draft'), ('testing', 'approved'),
            ('approved', 'rolling_out'), ('rolling_out', 'live'), ('rolling_out', 'stopped'),
            ('live', 'stopped'), ('stopped', 'rolling_out'), ('live', 'retired'),
            ('stopped', 'retired')) THEN
            RAISE EXCEPTION 'no such step of a version' USING ERRCODE = 'WC003';
        END IF;
        IF (NEW.mini_app_id, NEW.number) <> (OLD.mini_app_id, OLD.number) OR (
            (OLD.state <> 'draft' OR NEW.state <> 'draft') AND (NEW.revision, NEW.artifact,
                NEW.scopes, NEW.capabilities, NEW.addresses, NEW.age_limit, NEW.categories,
                NEW.opening_hours, NEW.link) IS DISTINCT FROM (OLD.revision, OLD.artifact,
                OLD.scopes, OLD.capabilities, OLD.addresses, OLD.age_limit, OLD.categories,
                OLD.opening_hours, OLD.link)) THEN
            RAISE EXCEPTION 'what was sent in cannot change' USING ERRCODE = 'WC003';
        END IF;
        IF (NEW.reviewer, NEW.second_reviewer, NEW.checklist)
            IS DISTINCT FROM (OLD.reviewer, OLD.second_reviewer, OLD.checklist)
            AND OLD.state <> 'testing' THEN
            RAISE EXCEPTION 'a review is made in the test area' USING ERRCODE = 'WC003';
        END IF;
        IF OLD.state = 'approved' AND NEW.state = 'rolling_out' THEN
            IF NEW.rollout_share IS DISTINCT FROM NEW.rollout_steps[1]
                OR NEW.step_since IS DISTINCT FROM now_ms
                OR NEW.rollout_steps[cardinality(NEW.rollout_steps)] IS DISTINCT FROM 1000000
                OR EXISTS (SELECT 1 FROM generate_subscripts(NEW.rollout_steps, 1) AS i
                    WHERE NEW.rollout_steps[i] <= coalesce(NEW.rollout_steps[i - 1], 0)) THEN
                RAISE EXCEPTION 'a rollout begins at its first step' USING ERRCODE = 'WC003';
            END IF;
        ELSIF OLD.state = 'stopped' AND NEW.state = 'rolling_out' THEN
            IF NOT market.two_staff(NEW.resumed_by, NEW.resumed_second)
                OR NEW.resumed_by = ANY (OLD.stoppers)
                OR NEW.resumed_second = ANY (OLD.stoppers)
                OR NEW.step_since IS DISTINCT FROM now_ms
                OR (NEW.rollout_share, NEW.rollout_steps, NEW.step_seconds)
                    IS DISTINCT FROM (OLD.rollout_share, OLD.rollout_steps, OLD.step_seconds) THEN
                RAISE EXCEPTION 'a restart needs two others' USING ERRCODE = 'WC003';
            END IF;
        ELSIF OLD.state <> 'approved' THEN
            IF (NEW.rollout_steps, NEW.step_seconds)
                IS DISTINCT FROM (OLD.rollout_steps, OLD.step_seconds) THEN
                RAISE EXCEPTION 'the steps of a rollout stay' USING ERRCODE = 'WC003';
            END IF;
            IF NEW.rollout_share <> OLD.rollout_share THEN
                place := array_position(OLD.rollout_steps, OLD.rollout_share);
                IF OLD.state <> 'rolling_out' OR NEW.state <> 'rolling_out'
                    OR NEW.rollout_share IS DISTINCT FROM OLD.rollout_steps[place + 1]
                    OR OLD.step_since + make_interval(secs => OLD.step_seconds) > now_ms
                    OR NEW.step_since IS DISTINCT FROM now_ms THEN
                    RAISE EXCEPTION 'too early or not the next step' USING ERRCODE = 'WC003';
                END IF;
            ELSIF NEW.step_since IS DISTINCT FROM OLD.step_since THEN
                RAISE EXCEPTION 'the time of a step stays' USING ERRCODE = 'WC003';
            END IF;
            IF OLD.state = 'rolling_out' AND NEW.state = 'live'
                AND OLD.step_since + make_interval(secs => OLD.step_seconds) > now_ms THEN
                RAISE EXCEPTION 'too early to be live' USING ERRCODE = 'WC003';
            END IF;
            IF OLD.state = 'stopped' AND NEW.state = 'stopped'
                AND NOT NEW.stoppers @> OLD.stoppers THEN
                RAISE EXCEPTION 'who stopped stays' USING ERRCODE = 'WC003';
            END IF;
        END IF;
    END IF;
    IF cardinality(NEW.addresses) > 0 AND EXISTS (SELECT 1 FROM market.mini_app AS a
        WHERE a.id = NEW.mini_app_id AND a.kind = 'plugin') THEN
        RAISE EXCEPTION 'a plugin has no addresses' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON market.version
    FOR EACH ROW EXECUTE FUNCTION market.guard_version();
ALTER TABLE market.version ENABLE ALWAYS TRIGGER guard;

CREATE FUNCTION market.lock_app(p_app text)
RETURNS TABLE (partner_id text, kind text, stoppers text[])
LANGUAGE sql VOLATILE AS $$
SELECT a.partner_id, a.kind, a.stoppers FROM market.mini_app AS a WHERE a.id = p_app FOR UPDATE
$$;
GRANT EXECUTE ON FUNCTION market.lock_app(text) TO market_write;

CREATE FUNCTION market.lock_version(p_app text, p_number integer)
RETURNS TABLE (state text, revision integer, artifact text, rollout_share integer)
LANGUAGE sql VOLATILE AS $$
SELECT v.state, v.revision, v.artifact, v.rollout_share
FROM market.version AS v WHERE v.mini_app_id = p_app AND v.number = p_number FOR UPDATE
$$;
GRANT EXECUTE ON FUNCTION market.lock_version(text, integer) TO market_write;

CREATE FUNCTION market.partner_apps(p_partner text)
RETURNS TABLE (id text)
LANGUAGE sql VOLATILE AS $$
SELECT a.id FROM market.mini_app AS a WHERE a.partner_id = p_partner ORDER BY a.id LIMIT 1000
FOR UPDATE
$$;
GRANT EXECUTE ON FUNCTION market.partner_apps(text) TO market_write;

CREATE FUNCTION market.lock_stoppers(p_app text, p_number integer)
RETURNS TABLE (stoppers text[])
LANGUAGE sql VOLATILE AS $$
SELECT v.stoppers FROM market.version AS v
WHERE v.mini_app_id = p_app AND (v.number = p_number OR (p_number = 0 AND v.stopped_with_app))
    AND v.state = 'stopped' ORDER BY v.number LIMIT 100 FOR UPDATE
$$;
GRANT EXECUTE ON FUNCTION market.lock_stoppers(text, integer) TO market_write;

CREATE FUNCTION market.offered(p_app text, p_person text)
RETURNS TABLE (number integer, state text, served boolean, artifact text, age_limit integer, addresses text[], capabilities text[], opening_hours text, scopes text[], kind text)
LANGUAGE sql VOLATILE AS $$
SELECT v.number, v.state, v.state = 'live' OR (v.state = 'rolling_out' AND v.rollout_share >
        ('x' || substr(encode(sha256(convert_to(p_person || ':' || v.mini_app_id || ':' || v.number,
            'UTF8')), 'hex'), 1, 8))::bit(32)::bigint % 1000000),
    v.artifact, v.age_limit, v.addresses, v.capabilities, v.opening_hours, v.scopes, a.kind
FROM market.version AS v JOIN market.mini_app AS a ON a.id = v.mini_app_id
WHERE v.mini_app_id = p_app AND v.state IN ('rolling_out', 'live', 'stopped')
ORDER BY v.number DESC LIMIT 20 FOR SHARE OF v
$$;
GRANT EXECUTE ON FUNCTION market.offered(text, text) TO market_write;

CREATE FUNCTION market.gate(p_app text)
RETURNS TABLE (partner_id text, partner_state text, stopped boolean)
LANGUAGE plpgsql VOLATILE AS $$
#variable_conflict use_column
BEGIN
    PERFORM 1 FROM market.partner AS p
    WHERE p.id = (SELECT a.partner_id FROM market.mini_app AS a WHERE a.id = p_app)
    FOR SHARE;
    PERFORM 1 FROM market.mini_app AS a WHERE a.id = p_app FOR SHARE;
    RETURN QUERY SELECT p.id, p.state, cardinality(a.stoppers) > 0
    FROM market.mini_app AS a JOIN market.partner AS p ON p.id = a.partner_id
    WHERE a.id = p_app;
END $$;
GRANT EXECUTE ON FUNCTION market.gate(text) TO market_write;

CREATE FUNCTION market.due_steps(p_limit bigint)
RETURNS TABLE (mini_app_id text, number integer, rollout_share integer)
LANGUAGE plpgsql VOLATILE AS $$
#variable_conflict use_column
DECLARE apps text[];
BEGIN
    SELECT coalesce(array_agg(d.mini_app_id), '{}') INTO apps FROM (
        SELECT v.mini_app_id FROM market.version AS v
        JOIN market.mini_app AS a ON a.id = v.mini_app_id
        JOIN market.partner AS p ON p.id = a.partner_id
        WHERE v.state = 'rolling_out' AND cardinality(a.stoppers) = 0 AND p.state = 'active'
            AND v.step_since + make_interval(secs => v.step_seconds) <= transaction_timestamp()
        ORDER BY v.mini_app_id LIMIT p_limit) AS d;
    PERFORM 1 FROM market.partner AS p
    WHERE p.id IN (SELECT a.partner_id FROM market.mini_app AS a WHERE a.id = ANY (apps))
    ORDER BY p.id FOR SHARE;
    PERFORM 1 FROM market.mini_app AS a WHERE a.id = ANY (apps) ORDER BY a.id FOR SHARE;
    RETURN QUERY SELECT v.mini_app_id, v.number, v.rollout_share
    FROM market.version AS v
    JOIN market.mini_app AS a ON a.id = v.mini_app_id
    JOIN market.partner AS p ON p.id = a.partner_id
    WHERE v.mini_app_id = ANY (apps) AND v.state = 'rolling_out'
        AND cardinality(a.stoppers) = 0 AND p.state = 'active'
        AND v.step_since + make_interval(secs => v.step_seconds) <= transaction_timestamp()
    ORDER BY v.mini_app_id;
END $$;
GRANT EXECUTE ON FUNCTION market.due_steps(bigint) TO market_write;

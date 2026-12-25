-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Access to data (MKT-030 to MKT-038) and the notices to partners. The module reads these
-- tables and changes them only through the functions: it cannot widen an access by hand, and
-- a code is used once, whoever writes.

CREATE TABLE market.access (
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    partner_id text NOT NULL REFERENCES market.partner (id),
    -- Random, so nothing of the person or of another partner can be read from it (MKT-032).
    customer_no text NOT NULL UNIQUE CHECK (customer_no ~ '^[a-z]{26}$'),
    since timestamptz NOT NULL DEFAULT date_trunc('milliseconds', transaction_timestamp()),
    deletion_state text NOT NULL DEFAULT 'none'
        CHECK (deletion_state IN ('none', 'told', 'confirmed', 'overdue')),
    deletion_asked_at timestamptz,
    deletion_due_at timestamptz,
    cause_id uuid NOT NULL,
    PRIMARY KEY (party_id, partner_id)
);
CREATE INDEX access_partner ON market.access (partner_id, deletion_state, customer_no);
CREATE INDEX access_due ON market.access (deletion_state, deletion_due_at);
SELECT kit.keep('market.access', 'state');

CREATE TABLE market.access_scope (
    party_id text NOT NULL,
    partner_id text NOT NULL,
    mini_app_id text NOT NULL REFERENCES market.mini_app (id),
    scope text NOT NULL CHECK (scope IN ('name', 'phone', 'email', 'age_over_18', 'address',
        'level')),
    consent_ref text NOT NULL CHECK (consent_ref ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    exchanged_at timestamptz,
    ended_at timestamptz,
    cause_id uuid NOT NULL,
    PRIMARY KEY (party_id, partner_id, mini_app_id, scope),
    FOREIGN KEY (party_id, partner_id) REFERENCES market.access (party_id, partner_id)
);
CREATE INDEX access_scope_app ON market.access_scope (mini_app_id);
SELECT kit.keep('market.access_scope', 'state');

CREATE TABLE market.access_code (
    code_hash text PRIMARY KEY CHECK (code_hash ~ '^[0-9a-f]{64}$'),
    party_id text NOT NULL,
    partner_id text NOT NULL,
    mini_app_id text NOT NULL REFERENCES market.mini_app (id),
    version integer NOT NULL,
    scopes text[] NOT NULL CHECK (cardinality(scopes) BETWEEN 1 AND 6),
    request_key text NOT NULL CHECK (request_key ~ '^[0-9a-f-]{36}$'),
    content text NOT NULL CHECK (content ~ '^[0-9a-f]{64}$'),
    expires_at timestamptz NOT NULL,
    used_at timestamptz,
    cause_id uuid NOT NULL,
    UNIQUE (party_id, request_key),
    FOREIGN KEY (party_id, partner_id) REFERENCES market.access (party_id, partner_id)
);
CREATE INDEX access_code_pair ON market.access_code (party_id, partner_id);
SELECT kit.keep('market.access_code', 'state');

REVOKE INSERT, UPDATE ON market.access, market.access_scope, market.access_code
    FROM market_write;

CREATE TABLE market.notice (
    partner_id text NOT NULL REFERENCES market.partner (id),
    kind text NOT NULL CHECK (kind IN ('deletion', 'payment')),
    subject text NOT NULL CHECK (subject ~ '^[A-Za-z0-9_]{1,40}$'),
    word text NOT NULL CHECK (word ~ '^[a-z_]{1,20}$'),
    state text NOT NULL DEFAULT 'waiting' CHECK (state IN ('waiting', 'confirmed', 'given_up')),
    since timestamptz NOT NULL DEFAULT date_trunc('milliseconds', transaction_timestamp()),
    cause_id uuid NOT NULL,
    PRIMARY KEY (kind, partner_id, subject)
);
CREATE INDEX notice_waiting ON market.notice (state, since);
CREATE INDEX notice_partner ON market.notice (partner_id);
SELECT kit.keep('market.notice', 'state');

-- Whether the mini app serves a version that was approved for every one of these scopes.
CREATE FUNCTION market.serves(p_app text, p_scopes text[]) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT 1 FROM market.mini_app AS a
        JOIN market.partner AS p ON p.id = a.partner_id AND p.state = 'active'
        JOIN market.version AS v ON v.mini_app_id = a.id
            AND v.state IN ('rolling_out', 'live') AND v.scopes @> p_scopes
        WHERE a.id = p_app AND cardinality(a.stoppers) = 0);
$$;
GRANT EXECUTE ON FUNCTION market.serves(text, text[]) TO market_write, market_read;

-- The code is made from a secret of the running program, so that the repeat of a request gets
-- the same code and no code is ever stored. Answers OK, REFUSED, KEY_REUSED or USED.
CREATE FUNCTION market.make_code(
    p_party text, p_app text, p_version bigint, p_scopes text[], p_consents text[],
    p_secret text, p_key text, p_content text, p_seconds bigint, p_customer_no text,
    OUT outcome text, OUT code text, OUT expires text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_partner text;
    v_content text := encode(sha256(convert_to(p_content, 'UTF8')), 'hex');
    v_hash text;
    found_code market.access_code;
BEGIN
    PERFORM pg_advisory_xact_lock(7382, hashtext(p_party));
    SELECT a.partner_id INTO v_partner FROM market.mini_app AS a WHERE a.id = p_app;
    PERFORM 1 FROM market.partner AS p WHERE p.id = v_partner FOR SHARE;
    PERFORM 1 FROM market.mini_app AS a WHERE a.id = p_app FOR SHARE;
    code := translate(left(encode(sha256(convert_to(
        p_secret || '|' || p_party || '|' || p_key || '|' || v_content, 'UTF8')), 'hex'), 40),
        '0123456789abcdef', 'abcdefghjkmnpqrs');
    v_hash := encode(sha256(convert_to(code, 'UTF8')), 'hex');
    SELECT c.* INTO found_code FROM market.access_code AS c
    WHERE c.party_id = p_party AND c.request_key = p_key FOR UPDATE;
    IF found_code.code_hash IS NOT NULL THEN
        outcome := CASE WHEN found_code.content <> v_content THEN 'KEY_REUSED'
            WHEN found_code.used_at IS NOT NULL THEN 'USED' ELSE 'OK' END;
    ELSIF cardinality(p_scopes) = 0 OR cardinality(p_scopes) <> cardinality(p_consents)
        OR NOT market.serves(p_app, p_scopes) THEN
        outcome := 'REFUSED';
    ELSE
        outcome := 'OK';
    END IF;
    IF outcome <> 'OK' THEN
        code := NULL;
        RETURN;
    END IF;
    IF found_code.code_hash IS NULL THEN
        INSERT INTO market.access (party_id, partner_id, customer_no)
        VALUES (p_party, v_partner, p_customer_no)
        ON CONFLICT (party_id, partner_id) DO NOTHING;
        INSERT INTO market.access_scope AS s
            (party_id, partner_id, mini_app_id, scope, consent_ref)
        SELECT p_party, v_partner, p_app, g.scope, g.consent
        FROM unnest(p_scopes, p_consents) AS g(scope, consent)
        ON CONFLICT (party_id, partner_id, mini_app_id, scope) DO UPDATE SET
            consent_ref = excluded.consent_ref, ended_at = NULL,
            exchanged_at = CASE WHEN s.ended_at IS NULL THEN s.exchanged_at END;
        INSERT INTO market.access_code (code_hash, party_id, partner_id, mini_app_id, version,
            scopes, request_key, content, expires_at)
        VALUES (v_hash, p_party, v_partner, p_app, p_version::integer, p_scopes, p_key,
            v_content, date_trunc('milliseconds',
                transaction_timestamp() + make_interval(secs => p_seconds::integer)))
        RETURNING * INTO found_code;
    ELSIF found_code.code_hash <> v_hash THEN
        -- The program has started again since the first answer: the old code ends.
        UPDATE market.access_code AS c SET code_hash = v_hash
        WHERE c.code_hash = found_code.code_hash;
    END IF;
    expires := to_char(found_code.expires_at AT TIME ZONE 'UTC',
        'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"');
END;
$$;

-- Ends these scopes of a person at a partner and asks for deletion (MKT-036).
CREATE FUNCTION market.end_access(
    p_party text, p_partner text, p_app text, p_scopes text[], p_days bigint
) RETURNS TABLE (scope text, customer_no text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    ended text[];
BEGIN
    PERFORM pg_advisory_xact_lock(7382, hashtext(p_party));
    WITH done AS (UPDATE market.access_scope AS s SET ended_at = transaction_timestamp()
        WHERE s.party_id = p_party AND s.partner_id = p_partner AND s.ended_at IS NULL
            AND (p_app IS NULL OR s.mini_app_id = p_app) AND s.scope = ANY (p_scopes)
        RETURNING s.scope AS name)
    SELECT array_agg(DISTINCT d.name) INTO ended FROM done AS d;
    IF ended IS NULL THEN
        RETURN;
    END IF;
    UPDATE market.access AS a SET deletion_state = 'told',
        deletion_asked_at = transaction_timestamp(),
        deletion_due_at = transaction_timestamp() + make_interval(days => p_days::integer)
    WHERE a.party_id = p_party AND a.partner_id = p_partner
        AND a.deletion_state IN ('none', 'confirmed');
    RETURN QUERY SELECT e.name, a.customer_no
    FROM unnest(ended) AS e(name), market.access AS a
    WHERE a.party_id = p_party AND a.partner_id = p_partner;
END;
$$;

-- Takes a code once (MKT-033). Answers OK, INVALID, STOPPED (the code stays unused) or
-- REUSED, after which the caller ends the access of the code.
CREATE FUNCTION market.use_code(
    p_hash text, p_partner text,
    OUT outcome text, OUT party text, OUT app text, OUT scopes text[], OUT customer_no text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    found_code market.access_code;
    v_party text;
BEGIN
    SELECT c.party_id INTO v_party FROM market.access_code AS c
    WHERE c.code_hash = p_hash AND c.partner_id = p_partner;
    IF v_party IS NULL THEN
        outcome := 'INVALID';
        RETURN;
    END IF;
    PERFORM pg_advisory_xact_lock(7382, hashtext(v_party));
    PERFORM 1 FROM market.partner AS p WHERE p.id = p_partner FOR SHARE;
    SELECT c.* INTO found_code FROM market.access_code AS c
    WHERE c.code_hash = p_hash AND c.partner_id = p_partner FOR UPDATE;
    party := v_party;
    app := found_code.mini_app_id;
    scopes := found_code.scopes;
    customer_no := (SELECT a.customer_no FROM market.access AS a
        WHERE a.party_id = v_party AND a.partner_id = p_partner);
    IF found_code.used_at IS NOT NULL THEN
        outcome := 'REUSED';
    ELSIF found_code.expires_at <= transaction_timestamp() THEN
        outcome := 'INVALID';
    ELSIF NOT market.serves(found_code.mini_app_id, found_code.scopes) THEN
        outcome := 'STOPPED';
    ELSE
        outcome := 'OK';
        UPDATE market.access_code AS c SET used_at = transaction_timestamp()
        WHERE c.code_hash = p_hash;
        UPDATE market.access_scope AS s SET exchanged_at = transaction_timestamp()
        WHERE s.party_id = v_party AND s.partner_id = p_partner
            AND s.mini_app_id = found_code.mini_app_id AND s.scope = ANY (found_code.scopes)
            AND s.ended_at IS NULL AND s.exchanged_at IS NULL;
        scopes := (SELECT coalesce(array_agg(s.scope), '{}') FROM market.access_scope AS s
            WHERE s.party_id = v_party AND s.partner_id = p_partner
                AND s.mini_app_id = found_code.mini_app_id
                AND s.scope = ANY (found_code.scopes) AND s.ended_at IS NULL);
    END IF;
END;
$$;

-- What a partner may be given of a person now, held until the end of the transaction.
CREATE FUNCTION market.lock_shared(p_party text, p_partner text)
RETURNS TABLE (scope text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
BEGIN
    PERFORM pg_advisory_xact_lock_shared(7382, hashtext(p_party));
    PERFORM 1 FROM market.partner AS p WHERE p.id = p_partner FOR SHARE;
    RETURN QUERY SELECT DISTINCT s.scope FROM market.access_scope AS s
    WHERE s.party_id = p_party AND s.partner_id = p_partner AND s.ended_at IS NULL
        AND s.exchanged_at IS NOT NULL AND market.serves(s.mini_app_id, ARRAY[s.scope]);
END;
$$;

CREATE FUNCTION market.confirm_deletion(p_partner text, p_customer_no text) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH done AS (UPDATE market.access AS a SET deletion_state = 'confirmed'
        WHERE a.partner_id = p_partner AND a.customer_no = p_customer_no
            AND a.deletion_state IN ('told', 'overdue')
        RETURNING 1)
    SELECT CASE WHEN EXISTS (SELECT 1 FROM done) THEN 'DONE' ELSE 'NONE' END;
$$;

CREATE FUNCTION market.overdue_deletions(p_limit bigint)
RETURNS TABLE (partner_id text)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH due AS MATERIALIZED (SELECT a.party_id, a.partner_id FROM market.access AS a
        WHERE a.deletion_state = 'told' AND a.deletion_due_at < transaction_timestamp()
        ORDER BY a.party_id, a.partner_id LIMIT p_limit FOR UPDATE)
    UPDATE market.access AS a SET deletion_state = 'overdue'
    FROM due WHERE a.party_id = due.party_id AND a.partner_id = due.partner_id
    RETURNING a.partner_id;
$$;

GRANT EXECUTE ON FUNCTION
    market.make_code(text, text, bigint, text[], text[], text, text, text, bigint, text),
    market.end_access(text, text, text, text[], bigint),
    market.use_code(text, text),
    market.lock_shared(text, text),
    market.confirm_deletion(text, text),
    market.overdue_deletions(bigint)
    TO market_write;

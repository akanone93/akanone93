-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What is still to be told of orders (BUS-021, BUS-023), and company software (BUS-100 to
-- BUS-102). The role of the module reads; everything changes through the functions here.

CREATE TABLE business.order_notice (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id text NOT NULL REFERENCES business.account (id),
    kind text NOT NULL CHECK (kind IN ('returned', 'mandates')),
    order_ids text[] NOT NULL CHECK (cardinality(order_ids) > 0),
    party_ids text[] NOT NULL,
    told boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL
);
CREATE INDEX order_notice_open ON business.order_notice (id) WHERE NOT told;
SELECT kit.keep('business.order_notice', 'state');
REVOKE INSERT, UPDATE, DELETE ON business.order_notice FROM business_write;

-- Gives the notices that were not told yet and marks them, in one statement.
CREATE FUNCTION business.take_notices(p_limit integer) RETURNS jsonb
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH due AS (SELECT n.id FROM business.order_notice n WHERE NOT n.told ORDER BY n.id
        LIMIT p_limit FOR UPDATE SKIP LOCKED
    ), done AS (UPDATE business.order_notice n SET told = true FROM due WHERE n.id = due.id
        RETURNING n.account_id, n.kind, n.order_ids, n.party_ids)
    SELECT coalesce(jsonb_agg(jsonb_build_object('account', d.account_id, 'kind', d.kind,
        'orders', to_jsonb(d.order_ids), 'parties', to_jsonb(d.party_ids))), '[]')
    FROM done d;
$$;
REVOKE EXECUTE ON FUNCTION business.take_notices(integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION business.take_notices(integer) TO business_write;
-- The list of changes shows what proposed rules would have asked for (BUS-025).
GRANT EXECUTE ON FUNCTION business.try_rules(text, jsonb, jsonb, text) TO business_read;

CREATE TABLE business.technical_user (
    id uuid PRIMARY KEY,
    account_id text NOT NULL REFERENCES business.account (id),
    -- The principal under which the software calls; it is nobody else.
    party_id text NOT NULL UNIQUE CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    key_fingerprint text NOT NULL UNIQUE CHECK (key_fingerprint ~ '^[0-9a-f]{64}$'),
    payment_key_fingerprint text CHECK (payment_key_fingerprint ~ '^[0-9a-f]{64}$'
        AND payment_key_fingerprint <> key_fingerprint),
    -- Software only creates, and sees deliveries of statements: never approves or
    -- administers (BUS-101).
    rights jsonb NOT NULL CHECK (jsonb_typeof(rights) = 'array' AND NOT jsonb_path_exists(
        rights, '$[*] ? (@.service == "BUSINESS_RIGHT_SERVICE_STATEMENTS"
            && @.actions[*] != "BUSINESS_ACTION_VIEW"
            || @.service != "BUSINESS_RIGHT_SERVICE_STATEMENTS"
            && @.actions[*] != "BUSINESS_ACTION_CREATE")')),
    allowed_addresses text[] NOT NULL CHECK (cardinality(allowed_addresses) BETWEEN 1 AND 20),
    state text NOT NULL CHECK (state IN ('active', 'revoked')),
    last_used_at timestamptz,
    cause_id uuid NOT NULL
);
CREATE INDEX technical_user_account ON business.technical_user (account_id, id);
SELECT kit.keep('business.technical_user', 'state');
REVOKE INSERT, UPDATE, DELETE ON business.technical_user FROM business_write;

-- Signed calls of company software that were taken once (BUS-100).
CREATE TABLE business.software_call (
    fingerprint text NOT NULL REFERENCES business.technical_user (key_fingerprint),
    signed_at timestamptz NOT NULL,
    request_key text NOT NULL CHECK (length(request_key) BETWEEN 1 AND 100),
    cause_id uuid NOT NULL,
    PRIMARY KEY (fingerprint, signed_at, request_key)
);
SELECT kit.keep('business.software_call', 'history');
REVOKE INSERT ON business.software_call FROM business_write;

-- Takes a call whose signature holds: a living key, an allowed address, in time by the clock
-- of the database, and never twice. Answers the principal, or nothing.
CREATE FUNCTION business.take_call(p_public_key text, p_address text, p_signed_at timestamptz,
    p_request_key text, p_skew integer) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    print text := encode(sha256(decode(p_public_key, 'base64')), 'hex');
    principal text;
BEGIN
    IF abs(extract(epoch FROM transaction_timestamp() - p_signed_at)) > least(p_skew, 900) THEN
        RETURN NULL;
    END IF;
    UPDATE business.technical_user t SET last_used_at = date_trunc('milliseconds',
        transaction_timestamp())
    WHERE t.key_fingerprint = print AND t.state = 'active'
        AND p_address = ANY (t.allowed_addresses)
    RETURNING t.party_id INTO principal;
    IF principal IS NULL THEN
        RETURN NULL;
    END IF;
    INSERT INTO business.software_call (fingerprint, signed_at, request_key)
    VALUES (print, p_signed_at, p_request_key) ON CONFLICT DO NOTHING;
    IF NOT FOUND THEN
        RETURN NULL;
    END IF;
    RETURN principal;
END $$;

-- Ends the access of company software at once.
CREATE FUNCTION business.revoke_technical_user(p_account text, p_id uuid, p_person text)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE business.technical_user SET state = 'revoked'
    WHERE id = p_id AND account_id = p_account;
    IF NOT FOUND THEN
        RETURN 'NOT_FOUND';
    END IF;
    PERFORM business.note(p_account, p_person, 'technical_user.revoked', p_id::text, NULL);
    RETURN 'OK';
END $$;

REVOKE EXECUTE ON FUNCTION business.take_call(text, text, timestamptz, text, integer),
    business.revoke_technical_user(text, uuid, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION business.take_call(text, text, timestamptz, text, integer),
    business.revoke_technical_user(text, uuid, text) TO business_write;

-- With the company its software ends as well, whatever closes it (BUS-120).
CREATE FUNCTION business.software_ends() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE business.technical_user SET state = 'revoked'
    WHERE account_id = NEW.id AND state = 'active';
    RETURN NULL;
END $$;
CREATE TRIGGER software_ends AFTER UPDATE ON business.account FOR EACH ROW
    WHEN (NEW.state = 'closed' AND OLD.state <> 'closed')
    EXECUTE FUNCTION business.software_ends();
ALTER TABLE business.account ENABLE ALWAYS TRIGGER software_ends;

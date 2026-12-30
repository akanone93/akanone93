-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The sign-in for other tools (STF-050): one code for one session, client and address, redeemed
-- once with the verifier of PKCE (S256), and another person ID for each client.

CREATE TABLE staff.oidc_code (
    cause_id uuid NOT NULL,
    code_hash bytea PRIMARY KEY CHECK (octet_length(code_hash) = 32),
    client_id uuid NOT NULL REFERENCES staff.client,
    session_id uuid NOT NULL REFERENCES staff.session,
    redirect_address text NOT NULL,
    challenge bytea NOT NULL CHECK (octet_length(challenge) = 32),
    nonce text NOT NULL CHECK (nonce ~ '^[A-Za-z0-9._~-]{16,128}$'),
    expires_at timestamptz NOT NULL CHECK (expires_at <= transaction_timestamp() + interval '60 seconds'),
    used_at timestamptz
);
SELECT kit.keep('staff.oidc_code', 'state');

CREATE TABLE staff.oidc_subject (
    cause_id uuid NOT NULL,
    client_id uuid NOT NULL REFERENCES staff.client,
    person_id uuid NOT NULL REFERENCES staff.person,
    subject uuid NOT NULL UNIQUE DEFAULT gen_random_uuid(),
    PRIMARY KEY (client_id, person_id)
);
SELECT kit.keep('staff.oidc_subject', 'history');

REVOKE INSERT, UPDATE ON staff.oidc_code, staff.oidc_subject FROM staff_write;

-- A session that is open, of an active person of a group of the client.
CREATE FUNCTION staff.oidc_may(p_session uuid, p_client uuid) RETURNS uuid
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT p.id FROM staff.session AS s
    JOIN staff.person AS p ON p.id = s.person_id
    JOIN staff.client AS c ON c.id = p_client AND p.person_group = ANY (c.groups)
    WHERE s.id = p_session AND s.ended_at IS NULL AND s.ends_at > transaction_timestamp()
        AND p.state = 'active'
$$;

CREATE FUNCTION staff.oidc_issue(p_session uuid, p_client uuid, p_address text,
    p_challenge bytea, p_method text, p_nonce text
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    code text := replace(gen_random_uuid()::text || gen_random_uuid()::text, '-', '');
BEGIN
    IF p_method IS DISTINCT FROM 'S256' OR octet_length(p_challenge) IS DISTINCT FROM 32
        OR p_nonce !~ '^[A-Za-z0-9._~-]{16,128}$' THEN
        RETURN NULL;
    END IF;
    IF NOT EXISTS (SELECT FROM staff.client AS c WHERE c.id = p_client
            AND p_address = ANY (c.redirect_addresses))
        OR staff.oidc_may(p_session, p_client) IS NULL THEN
        RETURN NULL;
    END IF;
    INSERT INTO staff.oidc_code (code_hash, client_id, session_id, redirect_address, challenge,
        nonce, expires_at)
    VALUES (sha256(convert_to(code, 'UTF8')), p_client, p_session, p_address, p_challenge,
        p_nonce, transaction_timestamp() + interval '60 seconds');
    RETURN code;
END;
$$;

-- Every attempt uses the code up, also a wrong one. Nothing comes back for a refusal.
CREATE FUNCTION staff.oidc_redeem(p_code text, p_client uuid, p_address text, p_verifier text,
    OUT subject uuid, OUT nonce text
) RETURNS SETOF record
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found staff.oidc_code;
    person uuid;
BEGIN
    UPDATE staff.oidc_code AS c SET used_at = transaction_timestamp()
    WHERE c.code_hash = sha256(convert_to(p_code, 'UTF8')) AND c.used_at IS NULL
    RETURNING c.* INTO found;
    IF found.code_hash IS NULL OR found.expires_at <= transaction_timestamp()
        OR found.client_id IS DISTINCT FROM p_client
        OR found.redirect_address IS DISTINCT FROM p_address
        OR p_verifier !~ '^[A-Za-z0-9._~-]{43,128}$'
        OR sha256(convert_to(p_verifier, 'UTF8')) IS DISTINCT FROM found.challenge THEN
        RETURN;
    END IF;
    person := staff.oidc_may(found.session_id, p_client);
    IF person IS NULL THEN
        RETURN;
    END IF;
    INSERT INTO staff.oidc_subject (client_id, person_id) VALUES (p_client, person)
    ON CONFLICT DO NOTHING;
    RETURN QUERY SELECT s.subject, found.nonce FROM staff.oidc_subject AS s
    WHERE s.client_id = p_client AND s.person_id = person;
END;
$$;

REVOKE EXECUTE ON FUNCTION staff.oidc_may(uuid, uuid),
    staff.oidc_issue(uuid, uuid, text, bytea, text, text),
    staff.oidc_redeem(text, uuid, text, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION staff.oidc_issue(uuid, uuid, text, bytea, text, text),
    staff.oidc_redeem(text, uuid, text, text) TO staff_write;

-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The only ways to change parties. Each function locks the party first.

CREATE FUNCTION party.create_party(
    p_id uuid, p_kind text, p_language text, p_segment text, p_precision text,
    p_contact bytea, p_protected bytea, p_version integer, p_residence bytea, p_dob bytea,
    p_gender bytea, p_dob_hash bytea) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO party.party (id, kind, state, level, language, segment, birth_precision,
            contact_key, protected_key, key_version, residence, dob, gender, dob_hash)
        VALUES (p_id, p_kind, 'prospect', 'level0', p_language, p_segment, p_precision,
            p_contact, p_protected, p_version, p_residence, p_dob, p_gender, p_dob_hash);
$$;

CREATE FUNCTION party.add_names(
    p_id uuid, p_scripts text[], p_given bytea[], p_fathers bytea[], p_grandfathers bytea[],
    p_family bytea[], p_display bytea[], p_preferred bytea[], p_verified boolean[],
    p_sources text[], p_hashes bytea[]) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO party.name (party_id, script, given, fathers, grandfathers, family, display,
            preferred, verified, source)
        SELECT p_id, u.* FROM unnest(p_scripts, p_given, p_fathers, p_grandfathers, p_family,
            p_display, p_preferred, p_verified, p_sources) AS u;
    INSERT INTO party.name_part (party_id, part_hash)
        SELECT DISTINCT p_id, h FROM unnest(p_hashes) AS h;
$$;

CREATE FUNCTION party.add_organisation(
    p_id uuid, p_legal bytea, p_trade bytea, p_number bytea, p_hash bytea, p_form text,
    p_date bytea, p_activity text, p_verified boolean, p_source text) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO party.organisation (party_id, legal_name, trade_name, registration_number,
            registration_hash, legal_form, registration_date, activity_code, verified, source)
        SELECT p.id, p_legal, p_trade, p_number, p_hash, p_form, p_date, p_activity,
            p_verified, p_source
        FROM party.party AS p WHERE p.id = p_id AND p.kind = 'organisation';
$$;

-- Locks a party for the change that follows.
CREATE FUNCTION party.lock_party(
    p_id uuid, OUT state text, OUT level text, OUT contact_key bytea, OUT protected_key bytea)
RETURNS SETOF record LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT p.state, p.level, p.contact_key, p.protected_key FROM party.party AS p
        WHERE p.id = p_id FOR UPDATE;
$$;

-- Outcomes: done, same, state, not_found.
CREATE FUNCTION party.set_level(p_id uuid, p_level text, OUT outcome text, OUT old_level text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    one party.party%ROWTYPE;
BEGIN
    SELECT p.* INTO one FROM party.party AS p WHERE p.id = p_id FOR UPDATE;
    old_level := coalesce(one.level, '');
    outcome := CASE WHEN one.id IS NULL OR one.state = 'erased' THEN 'not_found'
        WHEN one.state NOT IN ('prospect', 'active', 'restricted') THEN 'state'
        WHEN one.level = p_level THEN 'same' ELSE 'done' END;
    IF outcome = 'done' THEN
        UPDATE party.party SET level = p_level, etag = etag + 1 WHERE id = p_id;
    END IF;
END;
$$;

-- Outcomes: done, same, state, not_found. A restriction is a reason that is added; the party
-- returns to active only when no reason remains (PTY-008).
CREATE FUNCTION party.set_status(
    p_id uuid, p_state text, p_source text, p_reason text, p_actor text,
    OUT outcome text, OUT old_state text, OUT new_state text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    one party.party%ROWTYPE;
BEGIN
    SELECT p.* INTO one FROM party.party AS p WHERE p.id = p_id FOR UPDATE;
    old_state := coalesce(one.state, '');
    new_state := old_state;
    IF one.id IS NULL OR one.state = 'erased' THEN
        outcome := 'not_found';
        RETURN;
    END IF;
    -- Death needs its own way with a document, erasure its own function.
    IF p_state NOT IN ('active', 'restricted', 'closed') THEN
        outcome := 'state';
        RETURN;
    END IF;
    IF p_state = 'restricted' THEN
        IF p_source IS NULL OR one.state NOT IN ('active', 'restricted') THEN
            outcome := 'state';
            RETURN;
        END IF;
        INSERT INTO party.restriction (party_id, source, reason_code)
            VALUES (p_id, p_source, p_reason)
            ON CONFLICT (party_id, source, reason_code) WHERE lifted_at IS NULL DO NOTHING;
        new_state := 'restricted';
    ELSIF p_state = 'active' AND one.state = 'restricted' THEN
        IF p_source IS NULL THEN
            outcome := 'state';
            RETURN;
        END IF;
        UPDATE party.restriction SET lifted_at = clock_timestamp()
            WHERE party_id = p_id AND source = p_source AND lifted_at IS NULL;
        IF NOT EXISTS (SELECT FROM party.restriction AS r
                WHERE r.party_id = p_id AND r.lifted_at IS NULL) THEN
            new_state := 'active';
        END IF;
    ELSIF p_state = one.state THEN
        outcome := 'same';
        RETURN;
    ELSIF (one.state, p_state) IN (('prospect', 'active'), ('prospect', 'closed'),
        ('active', 'closed'), ('restricted', 'closed'), ('deceased', 'closed'))
        OR ((one.state, p_state) = ('closed', 'active') AND NOT EXISTS (
            SELECT FROM party.restriction AS r WHERE r.party_id = p_id AND r.lifted_at IS NULL))
    THEN
        new_state := p_state;
    ELSE
        outcome := 'state';
        RETURN;
    END IF;
    outcome := CASE WHEN new_state = old_state THEN 'same' ELSE 'done' END;
    IF outcome = 'done' THEN
        UPDATE party.party SET state = new_state, etag = etag + 1 WHERE id = p_id;
        INSERT INTO party.history (party_id, field, source, actor)
            VALUES (p_id, 'state', p_source, p_actor);
    END IF;
END;
$$;

-- Outcomes: done, same, taken, locked, state, not_found.
CREATE FUNCTION party.set_identity_number(
    p_id uuid, p_register text, p_number bytea, p_hash bytea, p_verified boolean,
    p_source text, p_actor text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    one party.identity_number%ROWTYPE;
BEGIN
    PERFORM FROM party.party AS p WHERE p.id = p_id AND p.state <> 'erased' FOR UPDATE;
    IF NOT FOUND THEN
        RETURN 'not_found';
    END IF;
    -- One change at a time for each number, so that two parties cannot both take it.
    PERFORM pg_advisory_xact_lock(7390, hashtext(p_register || encode(p_hash, 'hex')));
    IF EXISTS (SELECT FROM party.identity_number AS n WHERE n.register = p_register
            AND n.number_hash = p_hash AND n.verified AND n.party_id <> p_id) THEN
        RETURN 'taken';
    END IF;
    SELECT n.* INTO one FROM party.identity_number AS n
        WHERE n.party_id = p_id AND n.register = p_register;
    IF one.party_id IS NOT NULL THEN
        IF one.number_hash = p_hash AND one.verified >= p_verified THEN
            RETURN 'same';
        END IF;
        -- A verified number changes only for a verified one with its source (PTY-050).
        IF one.verified AND (NOT p_verified OR p_source IS NULL) THEN
            RETURN 'locked';
        END IF;
    END IF;
    INSERT INTO party.identity_number AS n (party_id, register, number, number_hash, verified,
            source, verified_at)
        VALUES (p_id, p_register, p_number, p_hash, p_verified, p_source,
            CASE WHEN p_verified THEN clock_timestamp() END)
        ON CONFLICT (party_id, register) DO UPDATE SET number = excluded.number,
            number_hash = excluded.number_hash, verified = excluded.verified,
            source = excluded.source, verified_at = excluded.verified_at;
    INSERT INTO party.history (party_id, field, old_value, source, actor)
        VALUES (p_id, 'identity_number', one.number, p_source, p_actor);
    RETURN 'done';
END;
$$;

-- Outcomes: done, taken, primary, state, not_found.
CREATE FUNCTION party.add_contact(
    p_contact uuid, p_id uuid, p_type text, p_value bytea, p_hash bytea, p_method text,
    p_primary boolean) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held text;
BEGIN
    SELECT p.state INTO held FROM party.party AS p WHERE p.id = p_id FOR UPDATE;
    IF held IS NULL OR held = 'erased' THEN
        RETURN 'not_found';
    END IF;
    IF held NOT IN ('prospect', 'active') THEN
        RETURN 'state';
    END IF;
    INSERT INTO party.contact (id, party_id, type, value, value_hash, state, method,
            verified_at, is_primary)
        VALUES (p_contact, p_id, p_type, p_value, p_hash,
            CASE WHEN p_method IS NULL THEN 'pending' ELSE 'verified' END, p_method,
            CASE WHEN p_method IS NOT NULL THEN clock_timestamp() END, p_primary);
    INSERT INTO party.history (party_id, field, actor) VALUES (p_id, p_type, 'system');
    RETURN 'done';
EXCEPTION WHEN unique_violation THEN
    RETURN CASE WHEN EXISTS (SELECT FROM party.contact AS c WHERE c.value_hash = p_hash
        AND c.type = 'phone' AND c.state = 'verified') THEN 'taken' ELSE 'primary' END;
END;
$$;

-- Outcomes: erased, not_allowed, not_found (PTY-016, PTY-017).
CREATE FUNCTION party.erase(p_id uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    one party.party%ROWTYPE;
BEGIN
    SELECT p.* INTO one FROM party.party AS p WHERE p.id = p_id FOR UPDATE;
    IF one.id IS NULL OR one.state = 'erased' THEN
        RETURN 'not_found';
    END IF;
    IF one.state NOT IN ('closed', 'prospect') OR one.legal_hold THEN
        RETURN 'not_allowed';
    END IF;
    DELETE FROM party.name WHERE party_id = p_id;
    DELETE FROM party.name_part WHERE party_id = p_id;
    DELETE FROM party.organisation WHERE party_id = p_id;
    DELETE FROM party.contact WHERE party_id = p_id;
    DELETE FROM party.identity_number WHERE party_id = p_id;
    DELETE FROM party.restriction WHERE party_id = p_id;
    DELETE FROM party.history WHERE party_id = p_id;
    UPDATE party.party SET state = 'erased', contact_key = NULL, protected_key = NULL,
        residence = NULL, dob = NULL, gender = NULL, dob_hash = NULL, birth_precision = NULL,
        language = NULL, segment = NULL, findable = false, etag = etag + 1 WHERE id = p_id;
    RETURN 'erased';
END;
$$;

CREATE FUNCTION party.set_legal_hold(p_id uuid, p_held boolean) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE party.party SET legal_hold = p_held WHERE id = p_id AND state <> 'erased';
$$;

-- Replaces the wrapped keys only if they are still those that were read (PTY-013).
CREATE FUNCTION party.rewrap(
    p_id uuid, p_old_contact bytea, p_old_protected bytea, p_contact bytea,
    p_protected bytea, p_version integer) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE party.party SET contact_key = p_contact, protected_key = p_protected,
            key_version = p_version
        WHERE id = p_id AND contact_key = p_old_contact AND protected_key = p_old_protected
            AND key_version < p_version;
$$;

CREATE FUNCTION party.log_reading(
    p_parties uuid[], p_operation text, p_principal text, p_purpose text, p_reason text,
    p_fields text[]) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO party.reading (party_id, operation, principal, purpose, reason_code, fields)
        SELECT u, p_operation, p_principal, p_purpose, p_reason, p_fields
        FROM unnest(p_parties) AS u;
$$;

REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA party FROM PUBLIC;
GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA party TO party_write;

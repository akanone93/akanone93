-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- parties.md §3.3 and §3.5: a phone number or an email address, and a change of number, that
-- nobody proves within `party.contactProofLifetime` ends. An address has no proof of this kind
-- and stays. What waits now counts from this migration on.

ALTER TABLE party.contact ADD COLUMN added_at timestamptz NOT NULL DEFAULT now();
COMMENT ON COLUMN party.contact.added_at IS 'When the contact was recorded.';
CREATE INDEX contact_unproven ON party.contact (added_at)
    WHERE state = 'pending' AND type IN ('phone', 'email');

ALTER TABLE party.phone_change ADD COLUMN requested_at timestamptz NOT NULL DEFAULT now();
COMMENT ON COLUMN party.phone_change.requested_at IS 'When the change was asked for.';

CREATE OR REPLACE FUNCTION party.add_contact(
    p_contact uuid, p_id uuid, p_type text, p_value bytea, p_hash bytea, p_method text,
    p_primary boolean) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held text;
    phone boolean := p_type = 'phone' AND p_method IS NOT NULL;
BEGIN
    SELECT p.state INTO held FROM party.party AS p WHERE p.id = p_id FOR NO KEY UPDATE;
    IF held IS NULL OR held = 'erased' THEN
        RETURN 'not_found';
    END IF;
    IF held NOT IN ('prospect', 'active') THEN
        RETURN 'state';
    END IF;
    IF phone THEN
        PERFORM party.lock_number(p_hash);
        IF EXISTS (SELECT FROM party.contact AS c WHERE c.party_id = p_id
                AND c.type = 'phone' AND c.state = 'verified') THEN
            RETURN 'state';
        END IF;
        PERFORM party.free_of_closed(p_hash, p_id);
        IF EXISTS (SELECT FROM party.contact AS c WHERE c.value_hash = p_hash
                AND c.type = 'phone' AND c.state = 'verified') THEN
            RETURN 'taken';
        END IF;
    END IF;
    -- The proven value takes the place of the same value that waited for its proof.
    IF p_method IS NOT NULL THEN
        UPDATE party.contact SET state = 'removed'
            WHERE party_id = p_id AND type = p_type AND value_hash = p_hash AND state = 'pending';
    END IF;
    INSERT INTO party.contact (id, party_id, type, value, value_hash, state, method,
            verified_at, is_primary)
        VALUES (p_contact, p_id, p_type, p_value, p_hash,
            CASE WHEN p_method IS NULL THEN 'pending' ELSE 'verified' END, p_method,
            CASE WHEN p_method IS NOT NULL THEN clock_timestamp() END, p_primary);
    INSERT INTO party.history (party_id, field, actor) VALUES (p_id, p_type, 'system');
    RETURN 'done';
EXCEPTION WHEN unique_violation THEN
    RETURN 'primary';
END;
$$;

-- Ends what nobody has proven in time and names the contacts that are gone. A row that a proof
-- holds at this moment is left to it.
CREATE FUNCTION party.end_unproven(p_lifetime bigint, OUT party uuid, OUT kind text)
RETURNS SETOF record LANGUAGE plpgsql SECURITY DEFINER
SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    past timestamptz := clock_timestamp() - make_interval(secs => greatest(p_lifetime, 600));
BEGIN
    UPDATE party.phone_change SET state = 'cancelled' WHERE id IN (
        SELECT c.id FROM party.phone_change AS c
        WHERE c.state = 'requested' AND c.requested_at <= past
        ORDER BY c.requested_at LIMIT 100 FOR UPDATE SKIP LOCKED);
    FOR party, kind IN
        UPDATE party.contact AS gone SET state = 'removed' WHERE gone.id IN (
            SELECT c.id FROM party.contact AS c
            WHERE c.state = 'pending' AND c.type IN ('phone', 'email') AND c.added_at <= past
            ORDER BY c.added_at LIMIT 100 FOR UPDATE SKIP LOCKED)
        RETURNING gone.party_id, gone.type
    LOOP
        INSERT INTO party.history (party_id, field, actor) VALUES (party, kind, 'system');
        RETURN NEXT;
    END LOOP;
END;
$$;
REVOKE ALL ON FUNCTION party.end_unproven(bigint) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION party.end_unproven(bigint) TO party_write;

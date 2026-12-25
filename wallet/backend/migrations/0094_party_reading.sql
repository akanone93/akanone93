-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Reading of personal data (PTY-040 to PTY-045): the daily limit of full views of one person
-- of the staff and the alerts of refused readings.

CREATE INDEX reading_by_principal ON party.reading (principal, operation, at);

-- An alert holds no personal value: who asked, what and why it was refused.
CREATE TABLE party.alert (
    kind text NOT NULL CHECK (kind IN ('field_not_permitted', 'reveal_limit')),
    principal text NOT NULL,
    operation text NOT NULL,
    at timestamptz NOT NULL DEFAULT clock_timestamp(),
    cause_id uuid NOT NULL
);
CREATE INDEX alert_by_time ON party.alert (at);
SELECT kit.keep('party.alert', 'history');

CREATE FUNCTION party.raise_alert(p_kind text, p_principal text, p_operation text)
RETURNS void LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO party.alert (kind, principal, operation)
        VALUES (p_kind, p_principal, p_operation);
$$;

-- Outcomes: done, limit. One call at a time for each person, so that two cannot both take
-- the last place of the day.
CREATE FUNCTION party.reveal(
    p_party uuid, p_principal text, p_purpose text, p_reason text, p_fields text[],
    p_zone text, p_max bigint) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    since timestamptz := date_trunc('day', clock_timestamp() AT TIME ZONE p_zone)
        AT TIME ZONE p_zone;
BEGIN
    PERFORM pg_advisory_xact_lock(7391, hashtext(p_principal));
    IF NOT EXISTS (SELECT FROM party.reading AS r WHERE r.principal = p_principal
            AND r.operation = 'party.Get' AND r.at >= since AND r.party_id = p_party)
        AND (SELECT count(DISTINCT r.party_id) FROM party.reading AS r
            WHERE r.principal = p_principal AND r.operation = 'party.Get' AND r.at >= since)
            >= p_max
    THEN
        RETURN 'limit';
    END IF;
    INSERT INTO party.reading (party_id, operation, principal, purpose, reason_code, fields)
        VALUES (p_party, 'party.Get', p_principal, p_purpose, p_reason, p_fields);
    RETURN 'done';
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON party.alert FROM party_write;
REVOKE EXECUTE ON FUNCTION party.raise_alert(text, text, text),
    party.reveal(uuid, text, text, text, text[], text, bigint) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION party.raise_alert(text, text, text),
    party.reveal(uuid, text, text, text, text[], text, bigint) TO party_write;

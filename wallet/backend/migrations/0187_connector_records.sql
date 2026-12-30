-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- External codes and the record of each attempt (connectors.md §2.4, CNX-060, CNX-061,
-- CNX-080, CNX-082). Messages are kept only as the program has masked them.

ALTER TABLE connector.attempt
    ADD COLUMN request_hash text CHECK (request_hash ~ '^[0-9a-f]{64}$'),
    ADD COLUMN answer_hash text CHECK (answer_hash ~ '^[0-9a-f]{64}$'),
    ADD COLUMN masked jsonb NOT NULL DEFAULT '[]' CHECK (jsonb_typeof(masked) = 'array');

-- One row for each untranslated code and day, so that it is told once (CNX-061).
CREATE TABLE connector.unmapped (
    cause_id uuid NOT NULL,
    connector_id text NOT NULL REFERENCES connector.registration,
    code text NOT NULL CHECK (code ~ '^[A-Za-z0-9._:-]{1,35}$'),
    day date NOT NULL,
    PRIMARY KEY (connector_id, code, day)
);
SELECT kit.keep('connector.unmapped', 'history');

-- The reason of an external code, and whether it is the first time today that there is none.
CREATE FUNCTION connector.translated(p_connector text, p_code text, p_day date,
    OUT reason text, OUT first boolean) LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    SELECT t ->> 'reason' INTO reason FROM connector.registration AS r,
        jsonb_array_elements(r.rules -> 'translations') AS t
    WHERE r.connector_id = p_connector AND t ->> 'code' = p_code
    LIMIT 1;
    first := false;
    IF reason IS NULL THEN
        reason := 'EXTERNAL_REFUSED';
        INSERT INTO connector.unmapped (connector_id, code, day)
            VALUES (p_connector, p_code, p_day) ON CONFLICT DO NOTHING;
        first := FOUND;
    END IF;
END;
$$;
GRANT EXECUTE ON FUNCTION connector.translated(text, text, date) TO connector_write;

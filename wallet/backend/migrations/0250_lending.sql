-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Schema and roles. Each table that follows is registered with kit.keep, which
-- gives the rights of the roles; rules that protect money are constraints here.

SELECT kit.add_module('lending');
SELECT kit.add_part('lending', '{lending}', '{}');

-- One answer for each key of a caller and an operation.
CREATE TABLE lending.request (
    caller text NOT NULL,
    operation text NOT NULL,
    key uuid NOT NULL,
    content bytea NOT NULL CHECK (octet_length(content) = 32),
    answer text NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('lending.request', 'history');

-- Nobody else uses this key until the end of the transaction. NEW, SAME with the first answer,
-- or KEY_REUSED.
CREATE FUNCTION lending.take_key(p_caller text, p_operation text, p_key uuid, p_content text,
    OUT outcome text, OUT first_answer text
) LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found lending.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7400, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM lending.request AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE
        WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content <> sha256(convert_to(p_content, 'UTF8')) THEN 'KEY_REUSED'
        ELSE 'SAME' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END;
$$;
REVOKE ALL ON FUNCTION lending.take_key(text, text, uuid, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION lending.take_key(text, text, uuid, text) TO lending_write;

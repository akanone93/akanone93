-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- One answer for each key of a caller and an operation.

CREATE TABLE pricing.answer (
    caller text NOT NULL CHECK (caller ~ '^[A-Za-z0-9_.:-]{1,100}$'),
    operation text NOT NULL CHECK (operation ~ '^[A-Za-z]{1,40}$'),
    key uuid NOT NULL,
    content text NOT NULL CHECK (content ~ '^[A-Za-z0-9_.:/+{}\[\]",=~-]+$'),
    answer text NOT NULL CHECK (answer ~ '^[A-Za-z0-9_.:/+{}\[\]",=~-]+$'),
    answered_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('pricing.answer', 'passing');
REVOKE INSERT, UPDATE, DELETE ON pricing.answer FROM pricing_write;
CREATE INDEX answer_caller ON pricing.answer (caller);
CREATE FUNCTION pricing.take_key(
    p_caller text, p_operation text, p_key uuid, p_content text,
    OUT outcome text, OUT first_answer text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found pricing.answer;
BEGIN
    PERFORM pg_advisory_xact_lock(7321, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM pricing.answer AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content = p_content THEN 'SAME' ELSE 'KEY_REUSED' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END;
$$;

CREATE FUNCTION pricing.keep_answer(
    p_caller text, p_operation text, p_key uuid, p_content text, p_answer text
) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO pricing.answer (caller, operation, key, content, answer)
    VALUES (p_caller, p_operation, p_key, p_content, p_answer)
    RETURNING 'DONE';
$$;

GRANT EXECUTE ON FUNCTION pricing.take_key(text, text, uuid, text),
    pricing.keep_answer(text, text, uuid, text, text) TO pricing_write;

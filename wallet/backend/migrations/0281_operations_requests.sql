-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- One row for each key of a caller and an operation: a mark of the content, never the
-- content, and the first answer where one is kept (IDs, codes and times only).
CREATE TABLE operations.request (
    caller text NOT NULL,
    operation text NOT NULL,
    key uuid NOT NULL,
    content bytea NOT NULL CHECK (length(content) = 32),
    answer text CHECK (length(answer) <= 16384),
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('operations.request', 'history');

-- Nobody else uses this key until the end of the transaction. Answers NEW, SAME with the first
-- answer, or KEY_REUSED.
CREATE FUNCTION operations.take_key(
    p_caller text, p_operation text, p_key uuid, p_content bytea,
    OUT outcome text, OUT first_answer text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found operations.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7381, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM operations.request AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content = p_content THEN 'SAME' ELSE 'KEY_REUSED' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END $$;

CREATE FUNCTION operations.keep_answer(
    p_caller text, p_operation text, p_key uuid, p_content bytea, p_answer text
) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO operations.request (caller, operation, key, content, answer)
    VALUES (p_caller, p_operation, p_key, p_content, p_answer)
    RETURNING 'DONE';
$$;

REVOKE INSERT, UPDATE, DELETE ON operations.request FROM operations_write;
GRANT EXECUTE ON FUNCTION operations.take_key(text, text, uuid, bytea),
    operations.keep_answer(text, text, uuid, bytea, text) TO operations_write;

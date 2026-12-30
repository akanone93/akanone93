-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The ledger: one answer for each key. A change that arrives again with the same key, from the
-- same caller and for the same operation, gets the first answer and is not carried out again.
-- Class of advisory locks: 7306 one key.

CREATE TABLE ledger.request (
    caller text NOT NULL CHECK (caller ~ '^[A-Za-z0-9_.:-]{1,100}$'),
    operation text NOT NULL CHECK (operation ~ '^[A-Za-z]{1,40}$'),
    key uuid NOT NULL,
    -- The request and the answer as the interface writes them: IDs, codes, amounts and times.
    -- Without a space, so that no name and no free text fits.
    content text NOT NULL CHECK (content ~ '^[A-Za-z0-9_.:/+{}\[\]",=~-]+$'),
    answer text NOT NULL CHECK (answer ~ '^[A-Za-z0-9_.:/+{}\[\]",=~-]+$'),
    answered_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
COMMENT ON TABLE ledger.request IS 'The first answer of every key.';
SELECT kit.keep('ledger.request', 'history');

-- Nobody else uses this key until the end of the transaction. Answers NEW, SAME with the first
-- answer, or KEY_REUSED.
CREATE FUNCTION ledger.take_key(
    p_caller text, p_operation text, p_key uuid, p_content text,
    OUT outcome text, OUT first_answer text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found ledger.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7306, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM ledger.request AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content = p_content THEN 'SAME' ELSE 'KEY_REUSED' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END;
$$;

CREATE FUNCTION ledger.keep_answer(
    p_caller text, p_operation text, p_key uuid, p_content text, p_answer text
) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO ledger.request (caller, operation, key, content, answer)
    VALUES (p_caller, p_operation, p_key, p_content, p_answer)
    RETURNING 'DONE';
$$;

REVOKE INSERT, UPDATE, DELETE ON ledger.request FROM ledger_write;
GRANT EXECUTE ON FUNCTION ledger.take_key(text, text, uuid, text),
    ledger.keep_answer(text, text, uuid, text, text)
    TO ledger_write;

-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Limits of attempts (identity.md §4.11, IDN-120). The network address is personal: its count
-- is a keyed hash and may be deleted as soon as its hour is over, as may the pairs of phone and
-- number from which risk is told of a spread. Every other count stays for 30 days.

ALTER TABLE identity.attempt DROP CONSTRAINT attempt_kind_check;
ALTER TABLE identity.attempt ADD CONSTRAINT attempt_kind_check CHECK (kind IN ('number',
    'phone', 'address', 'payer_number', 'receiver', 'receiver_phone', 'cell',
    'phone_numbers', 'number_phones'));

CREATE INDEX attempt_short ON identity.attempt (window_at)
    WHERE kind IN ('address', 'phone_numbers', 'number_phones');

CREATE OR REPLACE FUNCTION identity.guard_attempt() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.window_at > transaction_timestamp() - (CASE
            WHEN OLD.kind IN ('address', 'phone_numbers', 'number_phones') THEN interval '1 hour'
            ELSE interval '30 days' END) THEN
            RAISE EXCEPTION 'attempt is still counted' USING ERRCODE = 'WC003';
        END IF;
        RETURN OLD;
    END IF;
    IF (NEW.kind, NEW.key_hash, NEW.window_at) IS DISTINCT FROM
        (OLD.kind, OLD.key_hash, OLD.window_at) OR NEW.count <= OLD.count THEN
        RAISE EXCEPTION 'a count only grows' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TABLE identity.attempt_pair (
    phone_hash bytea NOT NULL CHECK (octet_length(phone_hash) = 32),
    number_hash bytea NOT NULL CHECK (octet_length(number_hash) = 32),
    window_at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (phone_hash, number_hash, window_at)
);
COMMENT ON TABLE identity.attempt_pair IS
    'Which phone tried which number within an hour, both as keyed hashes.';
CREATE INDEX attempt_pair_past ON identity.attempt_pair (window_at);
SELECT kit.keep('identity.attempt_pair', 'passing');

CREATE FUNCTION identity.guard_attempt_pair() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' AND OLD.window_at <= transaction_timestamp() - interval '1 hour' THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION 'a pair stands for its hour' USING ERRCODE = 'WC003';
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE OR DELETE ON identity.attempt_pair
    FOR EACH ROW EXECUTE FUNCTION identity.guard_attempt_pair();
ALTER TABLE identity.attempt_pair ENABLE ALWAYS TRIGGER guard;

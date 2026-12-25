-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Payer codes (identity.md §2.6, §3.6, IDN-080..083). Only keyed hashes of a code are kept. The
-- database holds the ceiling, the receiver, the single use, the tries and the end, whoever asks.

GRANT EXECUTE ON FUNCTION identity.fresh_phone(uuid) TO identity_read;

ALTER TABLE identity.attempt DROP CONSTRAINT attempt_kind_check;
ALTER TABLE identity.attempt ADD CONSTRAINT attempt_kind_check CHECK (kind IN ('number',
    'phone', 'address', 'payer_number', 'receiver', 'receiver_phone', 'cell'));

CREATE TABLE identity.payer_code (
    approval_id uuid PRIMARY KEY,
    party_id uuid NOT NULL REFERENCES identity.access (party_id),
    purpose text NOT NULL
        CHECK (purpose IN ('cash_out', 'merchant_payment', 'balance_print', 'card_handout')),
    currency text CHECK (currency ~ '^[A-Z]{3}$'),
    ceiling bigint NOT NULL CHECK (ceiling >= 0),
    receiver_id text CHECK (receiver_id ~ '^(agt|mer)_[0-9a-z]{26}$'),
    content_hash bytea NOT NULL CHECK (octet_length(content_hash) = 32),
    nonce bytea NOT NULL CHECK (octet_length(nonce) = 32),
    digits smallint NOT NULL CHECK (digits BETWEEN 6 AND 10),
    digits_hash bytea NOT NULL CHECK (octet_length(digits_hash) = 32),
    scan_hash bytea NOT NULL CHECK (octet_length(scan_hash) = 32),
    state text NOT NULL DEFAULT 'active'
        CHECK (state IN ('active', 'redeemed', 'expired', 'ended')),
    wrong_tries smallint NOT NULL DEFAULT 0 CHECK (wrong_tries >= 0),
    max_tries smallint NOT NULL CHECK (max_tries BETWEEN 1 AND 3),
    redeemed_by text CHECK (redeemed_by ~ '^(agt|mer)_[0-9a-z]{26}$'),
    redeemed_for uuid,
    redeemed_operation text CHECK (char_length(redeemed_operation) <= 100),
    redeemed_movement uuid,
    redeemed_total bigint CHECK (redeemed_total > 0),
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    expires_at timestamptz NOT NULL,
    ended_at timestamptz,
    cause_id uuid NOT NULL,
    CHECK ((purpose IN ('cash_out', 'merchant_payment')) = (ceiling > 0)),
    CHECK ((ceiling > 0) = (currency IS NOT NULL)),
    CHECK (expires_at > created_at AND expires_at <= created_at + interval '30 minutes'),
    CHECK ((state = 'active') = (ended_at IS NULL)),
    CHECK (wrong_tries <= max_tries),
    CHECK ((state = 'redeemed') = (redeemed_by IS NOT NULL)),
    CHECK ((redeemed_by IS NULL) = (redeemed_for IS NULL)
        AND (redeemed_by IS NULL) = (redeemed_operation IS NULL)),
    CHECK (redeemed_total IS NULL OR (state = 'redeemed' AND redeemed_total <= ceiling)),
    CHECK (state <> 'redeemed' OR (ceiling > 0) = (redeemed_total IS NOT NULL)),
    CHECK (state <> 'redeemed' OR receiver_id IS NULL OR receiver_id = redeemed_by)
);
COMMENT ON TABLE identity.payer_code IS 'Codes with which an outlet or merchant acts once.';
CREATE UNIQUE INDEX payer_code_one ON identity.payer_code (party_id) WHERE state = 'active';
CREATE INDEX payer_code_latest ON identity.payer_code (party_id, created_at DESC);
CREATE UNIQUE INDEX payer_code_scan ON identity.payer_code (scan_hash);
SELECT kit.keep('identity.payer_code', 'state');

CREATE FUNCTION identity.guard_payer_code() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    access_state text;
BEGIN
    IF TG_OP = 'INSERT' THEN
        SELECT a.state INTO access_state FROM identity.access AS a
        WHERE a.party_id = NEW.party_id FOR SHARE;
        IF access_state IS DISTINCT FROM 'open' OR NEW.state <> 'active'
            OR NEW.wrong_tries <> 0 THEN
            RAISE EXCEPTION 'no code can be made' USING ERRCODE = 'WC003';
        END IF;
        NEW.created_at := transaction_timestamp();
        RETURN NEW;
    END IF;
    IF OLD.state <> 'active'
        OR (NEW.approval_id, NEW.party_id, NEW.purpose, NEW.currency, NEW.ceiling,
            NEW.receiver_id, NEW.content_hash, NEW.nonce, NEW.digits, NEW.digits_hash,
            NEW.scan_hash, NEW.max_tries, NEW.created_at, NEW.expires_at)
        IS DISTINCT FROM (OLD.approval_id, OLD.party_id, OLD.purpose, OLD.currency, OLD.ceiling,
            OLD.receiver_id, OLD.content_hash, OLD.nonce, OLD.digits, OLD.digits_hash,
            OLD.scan_hash, OLD.max_tries, OLD.created_at, OLD.expires_at)
        OR NEW.wrong_tries NOT IN (OLD.wrong_tries, OLD.wrong_tries + 1) THEN
        RAISE EXCEPTION 'a code is fixed' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'redeemed' THEN
        SELECT a.state INTO access_state FROM identity.access AS a
        WHERE a.party_id = NEW.party_id FOR SHARE;
        IF access_state IS DISTINCT FROM 'open' OR transaction_timestamp() >= OLD.expires_at
            OR NEW.wrong_tries <> OLD.wrong_tries THEN
            RAISE EXCEPTION 'the code cannot be used' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    -- The last wrong try ends the code in the same change.
    IF NEW.state = 'active' AND NEW.wrong_tries >= NEW.max_tries THEN
        NEW.state := 'ended';
    END IF;
    NEW.ended_at := CASE WHEN NEW.state = 'active' THEN NULL ELSE transaction_timestamp() END;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON identity.payer_code
    FOR EACH ROW EXECUTE FUNCTION identity.guard_payer_code();
ALTER TABLE identity.payer_code ENABLE ALWAYS TRIGGER guard;

-- A block or a closing ends the code in the same change (`IDN-056`).
CREATE FUNCTION identity.end_codes() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE identity.payer_code SET state = 'ended'
    WHERE party_id = NEW.party_id AND state = 'active';
    RETURN NULL;
END;
$$;
CREATE TRIGGER end_codes AFTER UPDATE OF state ON identity.access
    FOR EACH ROW WHEN (NEW.state <> OLD.state AND NEW.state <> 'open')
    EXECUTE FUNCTION identity.end_codes();
ALTER TABLE identity.access ENABLE ALWAYS TRIGGER end_codes;

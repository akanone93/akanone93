-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Checks of references (PMT-011 to PMT-016). A reference stands only in the vault; here are
-- its keyed hash, its masked form and the masked name of the holder.

-- One row for each check that reached a biller, so that references cannot be tried out.
CREATE TABLE payment.reference_check (
    cause_id uuid NOT NULL,
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    key uuid NOT NULL,
    checked_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    PRIMARY KEY (party_id, key)
);
SELECT kit.keep('payment.reference_check', 'history');
CREATE INDEX reference_check_time ON payment.reference_check (party_id, checked_at);

-- Counts a check, once for each key; false if the hour is used up (PMT-015). Checks of one
-- party wait for each other, so two at once cannot both take the last one.
CREATE FUNCTION payment.count_check(p_party text, p_key uuid, p_limit integer) RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7386, hashtext(p_party));
    IF EXISTS (SELECT 1 FROM payment.reference_check c
        WHERE c.party_id = p_party AND c.key = p_key) THEN
        RETURN true;
    END IF;
    IF (SELECT count(*) FROM payment.reference_check c WHERE c.party_id = p_party
        AND c.checked_at > clock_timestamp() - interval '1 hour') >= p_limit THEN
        RETURN false;
    END IF;
    INSERT INTO payment.reference_check (party_id, key)
    VALUES (p_party, p_key);
    RETURN true;
END;
$$;
GRANT EXECUTE ON FUNCTION payment.count_check(text, uuid, integer) TO payment_write;

CREATE TABLE payment.bill_lookup (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    biller_id text NOT NULL REFERENCES payment.biller (id),
    catalogue_version integer NOT NULL,
    reference_ref text NOT NULL CHECK (reference_ref ~ '^xac_[0-9a-z]{26}$'),
    reference_hash bytea NOT NULL CHECK (octet_length(reference_hash) = 32),
    -- A full number never fits.
    reference_masked text NOT NULL
        CHECK (reference_masked !~ '[0-9]{5}' AND reference_masked LIKE '%•%'),
    customer_name_masked text CHECK (customer_name_masked LIKE '%•%'
        AND char_length(customer_name_masked) <= 100),
    bill_no text CHECK (char_length(bill_no) <= 500),
    amount_due bigint CHECK (amount_due > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    due_date date,
    checked_at timestamptz NOT NULL,
    expires_at timestamptz NOT NULL,
    -- The longest `payment.billLifetime`.
    CHECK (expires_at > checked_at AND expires_at <= checked_at + interval '1 hour')
);
SELECT kit.keep('payment.bill_lookup', 'history');
CREATE INDEX bill_lookup_party ON payment.bill_lookup (party_id, id);
CREATE INDEX bill_lookup_biller ON payment.bill_lookup (biller_id);

CREATE FUNCTION payment.stamp_lookup() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    NEW.expires_at := transaction_timestamp() + (NEW.expires_at - NEW.checked_at);
    NEW.checked_at := transaction_timestamp();
    RETURN NEW;
END;
$$;
CREATE TRIGGER stamp BEFORE INSERT ON payment.bill_lookup
    FOR EACH ROW EXECUTE FUNCTION payment.stamp_lookup();

-- A customer says that what was shown is wrong (PMT-016).
CREATE TABLE payment.mismatch (
    cause_id uuid NOT NULL,
    lookup_id uuid PRIMARY KEY REFERENCES payment.bill_lookup (id),
    wrong text NOT NULL CHECK (wrong IN ('name', 'amount', 'other')),
    reported_at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
SELECT kit.keep('payment.mismatch', 'history');

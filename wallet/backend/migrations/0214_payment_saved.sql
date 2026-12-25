-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Saved billers, reminders and favourite numbers (§2.6). References, numbers and nicknames
-- stay in the vault; here stand their tokens, hashes and masked forms.

CREATE TABLE payment.saved_biller (
    cause_id uuid NOT NULL,
    id text PRIMARY KEY CHECK (id ~ '^sbl_[0-9a-z]{26}$'),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    biller_id text NOT NULL REFERENCES payment.biller (id),
    reference_ref text NOT NULL CHECK (reference_ref ~ '^xac_[0-9a-z]{26}$'),
    reference_hash bytea NOT NULL CHECK (octet_length(reference_hash) = 32),
    reference_masked text NOT NULL
        CHECK (reference_masked !~ '[0-9]{5}' AND reference_masked LIKE '%•%'),
    nickname_ref text CHECK (nickname_ref ~ '^nte_[0-9a-z]{26}$'),
    reminders boolean NOT NULL,
    removed boolean NOT NULL DEFAULT false,
    looked_at timestamptz,
    looked_on date,
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
SELECT kit.keep('payment.saved_biller', 'state');
CREATE UNIQUE INDEX saved_biller_once ON payment.saved_biller
    (party_id, biller_id, reference_hash) WHERE NOT removed;
CREATE INDEX saved_biller_list ON payment.saved_biller (party_id, created_at) WHERE NOT removed;
CREATE INDEX saved_biller_look ON payment.saved_biller (looked_at NULLS FIRST)
    WHERE reminders AND NOT removed;
CREATE INDEX saved_biller_biller ON payment.saved_biller (biller_id);

CREATE TABLE payment.reminder (
    cause_id uuid NOT NULL,
    saved_id text NOT NULL REFERENCES payment.saved_biller (id),
    bill_key bytea NOT NULL CHECK (octet_length(bill_key) = 32),
    moment text NOT NULL CHECK (moment IN ('before', 'due')),
    PRIMARY KEY (saved_id, bill_key, moment)
);
SELECT kit.keep('payment.reminder', 'history');

CREATE TABLE payment.favourite (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    number_ref text NOT NULL CHECK (number_ref ~ '^xac_[0-9a-z]{26}$'),
    number_hash bytea NOT NULL CHECK (octet_length(number_hash) = 32),
    number_masked text NOT NULL CHECK (number_masked !~ '[0-9]{5}' AND number_masked LIKE '%•%'),
    nickname_ref text CHECK (nickname_ref ~ '^nte_[0-9a-z]{26}$'),
    operator_code text NOT NULL CHECK (operator_code ~ '^[a-z0-9_]{1,64}$'),
    removed boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
SELECT kit.keep('payment.favourite', 'state');
CREATE UNIQUE INDEX favourite_once ON payment.favourite (party_id, number_hash)
    WHERE NOT removed;
CREATE INDEX favourite_list ON payment.favourite (party_id, created_at) WHERE NOT removed;

-- Whether a party may keep one favourite more (PMT-054). Those who ask wait for each other.
CREATE FUNCTION payment.favourite_room(p_party text, p_hash bytea, p_max int) RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7389, hashtext(p_party));
    IF EXISTS (SELECT 1 FROM payment.favourite f
        WHERE f.party_id = p_party AND f.number_hash = p_hash AND NOT f.removed) THEN
        RETURN true;
    END IF;
    RETURN (SELECT count(*) FROM payment.favourite f
        WHERE f.party_id = p_party AND NOT f.removed) < p_max;
END;
$$;
GRANT EXECUTE ON FUNCTION payment.favourite_room(text, bytea, int) TO payment_write;

-- Twins of one request wait here for each other.
CREATE INDEX request_key_twin ON payment.request_key (key);

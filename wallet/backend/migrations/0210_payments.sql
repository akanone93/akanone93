-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Schema and roles. Each table that follows is registered with kit.keep, which
-- gives the rights of the roles; rules that protect money are constraints here.
-- No column holds a name of a person, a phone number or a reference of a customer.

SELECT kit.add_module('payment');
SELECT kit.add_part('payments', '{payment}', '{}');

CREATE TABLE payment.request_key (
    cause_id uuid NOT NULL,
    caller text NOT NULL,
    operation text NOT NULL,
    key uuid NOT NULL,
    content_hash bytea NOT NULL CHECK (octet_length(content_hash) = 32),
    answer text,
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('payment.request_key', 'state');

-- One row for each import that took effect.
CREATE TABLE payment.catalogue (
    cause_id uuid NOT NULL,
    version integer PRIMARY KEY CHECK (version > 0),
    billers integer NOT NULL CHECK (billers > 0),
    imported_at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
SELECT kit.keep('payment.catalogue', 'history');
CREATE INDEX catalogue_time ON payment.catalogue (imported_at);

CREATE TABLE payment.biller (
    cause_id uuid NOT NULL,
    id text PRIMARY KEY CHECK (id ~ '^bil_[0-9a-z]{26}$'),
    source text NOT NULL CHECK (source IN ('connector', 'institution')),
    external_code text NOT NULL CHECK (external_code ~ '^[A-Za-z0-9_.-]{1,64}$'),
    version integer NOT NULL REFERENCES payment.catalogue (version),
    details text NOT NULL CHECK (char_length(details) <= 65536),
    ussd_code text CHECK (ussd_code ~ '^[0-9]{1,6}$'),
    category text NOT NULL,
    region text NOT NULL,
    kind text NOT NULL CHECK (kind IN ('bill', 'prepaid', 'airtime', 'data')),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    minimum bigint CHECK (minimum > 0),
    maximum bigint CHECK (maximum > 0),
    partial_allowed boolean NOT NULL,
    overpay_allowed boolean NOT NULL,
    reads_bill boolean NOT NULL,
    returns_token boolean NOT NULL,
    returns_receipt boolean NOT NULL,
    fee_rule_ref text,
    state text NOT NULL DEFAULT 'active' CHECK (state IN ('active', 'disturbed', 'stopped')),
    state_reason text CHECK (state_reason ~ '^[a-z0-9_]{1,64}$'),
    state_set_by text CHECK (state_set_by IN ('staff', 'measurement', 'catalogue')),
    CHECK (minimum <= maximum),
    UNIQUE (source, external_code),
    CONSTRAINT biller_ussd UNIQUE (ussd_code) DEFERRABLE INITIALLY DEFERRED
);
SELECT kit.keep('payment.biller', 'state');
CREATE INDEX biller_category ON payment.biller (category, id);
CREATE INDEX biller_region ON payment.biller (region, id);
CREATE INDEX biller_kind ON payment.biller (kind, id);
CREATE INDEX biller_state ON payment.biller (state);
CREATE INDEX biller_version ON payment.biller (version);

-- The states of a biller (§3.1): who may take it out of a state is part of the rule.
CREATE FUNCTION payment.guard_biller() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'active' THEN
            RAISE EXCEPTION 'a biller begins active' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id <> OLD.id OR NEW.source <> OLD.source OR NEW.external_code <> OLD.external_code THEN
        RAISE EXCEPTION 'a biller stays itself' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = OLD.state THEN
        IF OLD.state <> 'active' AND NEW.state_set_by IS DISTINCT FROM OLD.state_set_by
            AND NEW.state_set_by IS DISTINCT FROM 'staff' THEN
            RAISE EXCEPTION 'who set the state stays' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.state_set_by IS NULL THEN
        RAISE EXCEPTION 'a change of state has an author' USING ERRCODE = 'WC003';
    END IF;
    IF NOT (
        (OLD.state = 'active' AND NEW.state = 'disturbed'
            AND NEW.state_set_by IN ('staff', 'measurement'))
        OR (OLD.state = 'disturbed' AND NEW.state = 'active' AND (NEW.state_set_by = 'staff'
            OR (NEW.state_set_by = 'measurement' AND OLD.state_set_by = 'measurement')))
        OR (OLD.state IN ('active', 'disturbed') AND NEW.state = 'stopped'
            AND NEW.state_set_by IN ('staff', 'catalogue'))
        OR (OLD.state = 'stopped' AND NEW.state = 'active' AND (NEW.state_set_by = 'staff'
            OR (NEW.state_set_by = 'catalogue' AND OLD.state_set_by = 'catalogue')))
    ) THEN
        RAISE EXCEPTION 'the biller cannot take this state' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON payment.biller
    FOR EACH ROW EXECUTE FUNCTION payment.guard_biller();

CREATE TABLE payment.product (
    cause_id uuid NOT NULL,
    id text PRIMARY KEY CHECK (id ~ '^[A-Za-z0-9_.-]{1,64}$'),
    biller_id text NOT NULL REFERENCES payment.biller (id),
    version integer NOT NULL REFERENCES payment.catalogue (version),
    details text NOT NULL CHECK (char_length(details) <= 16384),
    price bigint NOT NULL CHECK (price > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    state text NOT NULL CHECK (state IN ('offered', 'withdrawn'))
);
SELECT kit.keep('payment.product', 'state');
CREATE INDEX product_biller ON payment.product (biller_id, id);
CREATE INDEX product_offered ON payment.product (state, version);

-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Merchants, their shops, tills, persons, codes, links, payments and what online shops use.
-- Every ID is kept in its text form with its prefix. Money is minor units in the one currency of
-- the merchant. A refusal leaves a function with a code of its own (`M` and the number of the
-- error), so that its transaction changes nothing.

SELECT kit.add_module('merchants');
SELECT kit.add_part('merchants', '{merchants}', '{}');

CREATE TABLE merchants.request (
    caller text NOT NULL CHECK (caller ~ '^[A-Za-z0-9_.:-]{1,100}$'),
    operation text NOT NULL CHECK (operation ~ '^[A-Za-z]{1,40}$'),
    key uuid NOT NULL,
    -- The hash of the request: it can hold a name, which this table does not.
    content bytea NOT NULL CHECK (length(content) = 32),
    answer text NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('merchants.request', 'history');

CREATE TABLE merchants.merchant (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id text NOT NULL UNIQUE CHECK (id ~ '^mer_[0-9a-z]{26}$'),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    application_id text UNIQUE CHECK (application_id ~ '^app_[0-9a-z]{26}$'),
    kind text NOT NULL CHECK (kind IN ('micro', 'sole_trader', 'company')),
    category text NOT NULL CHECK (category ~ '^[0-9]{4}$'),
    category_class text NOT NULL CHECK (category_class IN ('allowed', 'restricted')),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    language text NOT NULL,
    identified boolean NOT NULL DEFAULT false,
    -- The application, with its category, was decided with yes: by staff, or for the smallest kind
    -- in an allowed category by the rules.
    decided boolean NOT NULL DEFAULT false,
    decided_by text[] NOT NULL DEFAULT '{}',
    evidence uuid[] NOT NULL DEFAULT '{}' CHECK (cardinality(evidence) <= 20),
    -- What a payer sees. Only an approved name stands here (MER-020).
    public_name text CHECK (length(public_name) BETWEEN 1 AND 60),
    logo_ref uuid,
    name_fold text,
    name_keys text[] NOT NULL DEFAULT '{}',
    name_approved_by text[] NOT NULL DEFAULT '{}',
    proposed_name text CHECK (length(proposed_name) BETWEEN 1 AND 60),
    proposed_logo uuid,
    proposed_fold text,
    proposed_keys text[] NOT NULL DEFAULT '{}',
    flagged boolean NOT NULL DEFAULT false,
    fee_plan text NOT NULL CHECK (fee_plan ~ '^[a-z][a-z0-9_]{0,39}$'),
    contract_ref uuid,
    contract_version text,
    contract_accepted_at timestamptz,
    contract_approved_by text[] NOT NULL DEFAULT '{}',
    offered_ref uuid,
    offered_version text,
    offered_at timestamptz,
    asked_kind text CHECK (asked_kind IN ('sole_trader', 'company')),
    asked_application text UNIQUE CHECK (asked_application ~ '^app_[0-9a-z]{26}$'),
    asked_at timestamptz,
    asked_identified boolean NOT NULL DEFAULT false,
    asked_decided boolean NOT NULL DEFAULT false,
    asked_category text CHECK (asked_category ~ '^[0-9]{4}$'),
    asked_class text CHECK (asked_class IN ('allowed', 'restricted')),
    asked_evidence uuid[] NOT NULL DEFAULT '{}' CHECK (cardinality(asked_evidence) <= 20),
    timing text NOT NULL CHECK (timing IN ('standard', 'immediate', 'delayed')),
    -- The timing after the first days of a new merchant (MER-084).
    timing_after text NOT NULL CHECK (timing_after IN ('standard', 'immediate')),
    wallet_id text UNIQUE CHECK (wallet_id ~ '^wal_[0-9a-z]{26}$'),
    state text NOT NULL CHECK (state IN ('applied', 'checking', 'approved', 'active',
        'restricted', 'suspended', 'closed')),
    reason_code text CHECK (reason_code ~ '^[a-z][a-z0-9_]{0,59}$'),
    lifted_by text[] NOT NULL DEFAULT '{}',
    created_at timestamptz NOT NULL,
    first_payment_at timestamptz,
    price_etag bigint NOT NULL DEFAULT 0,
    etag bigint NOT NULL DEFAULT 1,
    CHECK ((public_name IS NULL) = (name_fold IS NULL)),
    CHECK ((public_name IS NULL) = (cardinality(name_approved_by) = 0)),
    CHECK ((proposed_name IS NULL) = (proposed_fold IS NULL)),
    CHECK ((contract_ref IS NULL) = (contract_accepted_at IS NULL)
        AND (contract_ref IS NULL) = (contract_version IS NULL)
        AND (contract_ref IS NULL) = (cardinality(contract_approved_by) = 0)),
    CHECK ((offered_ref IS NULL) = (offered_at IS NULL)
        AND (offered_ref IS NULL) = (offered_version IS NULL)),
    CHECK ((asked_kind IS NULL) = (asked_application IS NULL)),
    CHECK ((asked_category IS NULL) = (asked_class IS NULL)),
    CHECK (cardinality(contract_approved_by) IN (0, 2)
        AND contract_approved_by[1] IS DISTINCT FROM contract_approved_by[2]
        OR cardinality(contract_approved_by) = 0),
    -- Approved and later (MER-004, MER-005).
    CHECK (state NOT IN ('approved', 'active', 'restricted', 'suspended') OR (
        identified AND decided
        AND (kind = 'micro' OR (contract_ref IS NOT NULL AND public_name IS NOT NULL)))),
    CHECK (category_class = 'allowed' OR NOT decided OR cardinality(decided_by) = 2),
    CHECK (state NOT IN ('active', 'restricted', 'suspended') OR wallet_id IS NOT NULL)
);
CREATE UNIQUE INDEX merchant_one_open ON merchants.merchant (party_id) WHERE state <> 'closed';
CREATE UNIQUE INDEX merchant_name ON merchants.merchant (name_fold)
    WHERE state <> 'closed' AND name_fold IS NOT NULL;
CREATE INDEX merchant_proposed ON merchants.merchant (proposed_fold)
    WHERE state <> 'closed' AND proposed_fold IS NOT NULL;
CREATE INDEX merchant_like ON merchants.merchant USING gin (name_keys);
CREATE INDEX merchant_by_state ON merchants.merchant (state, row_id);
CREATE INDEX merchant_by_category ON merchants.merchant (category, row_id);
CREATE INDEX merchant_new ON merchants.merchant (first_payment_at) WHERE timing = 'delayed';

CREATE FUNCTION merchants.guard_merchant() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'applied' OR NEW.wallet_id IS NOT NULL OR NEW.public_name IS NOT NULL THEN
            RAISE EXCEPTION 'a merchant begins applied' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id <> OLD.id OR NEW.party_id <> OLD.party_id OR NEW.currency <> OLD.currency
        OR OLD.state = 'closed'
        OR (OLD.wallet_id IS NOT NULL AND NEW.wallet_id IS DISTINCT FROM OLD.wallet_id)
        OR (OLD.identified AND NOT NEW.identified)
        OR (OLD.first_payment_at IS NOT NULL
            AND NEW.first_payment_at IS DISTINCT FROM OLD.first_payment_at)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
            ('applied', 'checking'), ('applied', 'closed'), ('checking', 'approved'),
            ('checking', 'closed'), ('approved', 'active'), ('approved', 'closed'),
            ('active', 'restricted'), ('active', 'suspended'), ('active', 'closed'),
            ('restricted', 'active'), ('restricted', 'suspended'), ('restricted', 'closed'),
            ('suspended', 'active'), ('suspended', 'restricted'), ('suspended', 'closed'))) THEN
        RAISE EXCEPTION 'this change of a merchant is not allowed' USING ERRCODE = 'WC003';
    END IF;
    -- One person is not enough to end a suspension.
    IF OLD.state = 'suspended' AND NEW.state IN ('active', 'restricted') AND (
        cardinality(NEW.lifted_by) <> 2 OR NEW.lifted_by[1] = NEW.lifted_by[2]) THEN
        RAISE EXCEPTION 'two persons lift a suspension' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'suspended' AND OLD.state <> 'suspended' THEN
        NEW.lifted_by := '{}';
    END IF;
    -- Active needs a shop with a till (MER-005).
    IF OLD.state = 'approved' AND NEW.state = 'active' AND NOT EXISTS (
        SELECT FROM merchants.shop AS s JOIN merchants.till AS t ON t.shop_row = s.row_id
        WHERE s.merchant_row = NEW.row_id AND s.active AND t.active) THEN
        RAISE EXCEPTION 'a merchant needs a shop and a till' USING ERRCODE = 'WC003';
    END IF;
    NEW.etag := OLD.etag + 1;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_merchant BEFORE INSERT OR UPDATE ON merchants.merchant
    FOR EACH ROW EXECUTE FUNCTION merchants.guard_merchant();
SELECT kit.keep('merchants.merchant', 'state');

CREATE TABLE merchants.shop (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id text NOT NULL UNIQUE CHECK (id ~ '^sto_[0-9a-z]{26}$'),
    merchant_row bigint NOT NULL REFERENCES merchants.merchant,
    name text NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
    address_text text NOT NULL CHECK (length(address_text) BETWEEN 1 AND 200),
    latitude text,
    longitude text,
    language text NOT NULL,
    active boolean NOT NULL DEFAULT true,
    CHECK ((latitude IS NULL) = (longitude IS NULL)),
    UNIQUE (merchant_row, row_id)
);
SELECT kit.keep('merchants.shop', 'state');

-- The number is random with a check digit, and the module draws another one if it is taken.
CREATE TABLE merchants.till (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id text NOT NULL UNIQUE CHECK (id ~ '^til_[0-9a-z]{26}$'),
    shop_row bigint NOT NULL REFERENCES merchants.shop,
    number text NOT NULL UNIQUE CHECK (number ~ '^[1-9][0-9]{5,8}$'),
    active boolean NOT NULL DEFAULT true,
    device_id text CHECK (device_id ~ '^dev_[0-9a-z]{26}$'),
    sound boolean NOT NULL,
    spoken boolean NOT NULL
);
CREATE INDEX till_by_shop ON merchants.till (shop_row, row_id);
CREATE UNIQUE INDEX till_device ON merchants.till (device_id) WHERE device_id IS NOT NULL;
SELECT kit.keep('merchants.till', 'state');

CREATE TABLE merchants.person_access (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    merchant_row bigint NOT NULL REFERENCES merchants.merchant,
    -- Empty only for the owner, who has every shop.
    shop_row bigint,
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    role text NOT NULL CHECK (role IN ('owner', 'manager', 'cashier')),
    rights text[] NOT NULL CHECK (rights <@ '{sell,refund,report,manage}'),
    refund_limit bigint NOT NULL CHECK (refund_limit >= 0),
    refund_day_limit bigint NOT NULL CHECK (refund_day_limit >= 0),
    active boolean NOT NULL DEFAULT true,
    FOREIGN KEY (merchant_row, shop_row) REFERENCES merchants.shop (merchant_row, row_id),
    CHECK ((role = 'owner') = (shop_row IS NULL)),
    CHECK (role <> 'cashier' OR NOT 'manage' = ANY (rights))
);
CREATE UNIQUE INDEX access_owner ON merchants.person_access (merchant_row, party_id)
    WHERE shop_row IS NULL AND active;
CREATE UNIQUE INDEX access_shop ON merchants.person_access (shop_row, party_id) WHERE active;
CREATE INDEX access_of_party ON merchants.person_access (party_id, merchant_row) WHERE active;
CREATE INDEX access_of_merchant ON merchants.person_access (merchant_row, row_id);
SELECT kit.keep('merchants.person_access', 'state');

CREATE TABLE merchants.shift (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id uuid NOT NULL UNIQUE DEFAULT gen_random_uuid(),
    till_row bigint NOT NULL REFERENCES merchants.till,
    party_id text NOT NULL,
    opened_at timestamptz NOT NULL,
    closed_at timestamptz,
    counted boolean NOT NULL DEFAULT false,
    cash_entered bigint CHECK (cash_entered >= 0),
    CHECK (closed_at >= opened_at),
    CHECK (counted = (cash_entered IS NOT NULL)),
    CHECK (NOT counted OR closed_at IS NOT NULL)
);
CREATE UNIQUE INDEX shift_open ON merchants.shift (till_row, party_id) WHERE closed_at IS NULL;
CREATE INDEX shift_open_since ON merchants.shift (opened_at) WHERE closed_at IS NULL;
CREATE INDEX shift_of_party ON merchants.shift (party_id) WHERE closed_at IS NULL;
CREATE FUNCTION merchants.guard_shift() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.closed_at IS NOT NULL OR NEW.till_row <> OLD.till_row OR NEW.party_id <> OLD.party_id
        OR NEW.opened_at <> OLD.opened_at OR NEW.closed_at IS NULL THEN
        RAISE EXCEPTION 'a shift is closed once' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_shift BEFORE UPDATE ON merchants.shift
    FOR EACH ROW EXECUTE FUNCTION merchants.guard_shift();
SELECT kit.keep('merchants.shift', 'state');

-- Work outside that a change has caused: told, reported or ended elsewhere, once for each name.
CREATE TABLE merchants.errand (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    merchant_row bigint NOT NULL REFERENCES merchants.merchant,
    task text NOT NULL CHECK (task IN ('risk_case', 'review', 'tell', 'relation',
        'dispute', 'close_wallet')),
    name text NOT NULL,
    what jsonb NOT NULL,
    attempts integer NOT NULL DEFAULT 0,
    next_at timestamptz NOT NULL,
    done_at timestamptz,
    UNIQUE (task, name)
);
CREATE INDEX errand_due ON merchants.errand (next_at, row_id) WHERE done_at IS NULL;
SELECT kit.keep('merchants.errand', 'state');

-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Cards, their controls, authorisations of prepaid cards and repeats of requests. No column can
-- hold a card number: the last four digits are all that is kept of it (CRD-001).

SELECT kit.add_module('cards');
SELECT kit.add_part('cards', '{cards}', '{}');

-- The 16 bytes of an ID, by which its row is locked.
CREATE FUNCTION cards.row_of(p_id text) RETURNS uuid
LANGUAGE plpgsql IMMUTABLE STRICT SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    bits bit varying := B'';
    hex text := '';
BEGIN
    FOR i IN 5..30 LOOP
        bits := bits || (strpos('0123456789abcdefghjkmnpqrstvwxyz', substr(p_id, i, 1)) - 1)::bit(5);
    END LOOP;
    FOR i IN 0..31 LOOP
        hex := hex || to_hex(substring(bits FROM 3 + i * 4 FOR 4)::bit(4)::integer);
    END LOOP;
    RETURN hex::uuid;
END;
$$;
GRANT EXECUTE ON FUNCTION cards.row_of(text) TO cards_write;

CREATE TABLE cards.card (
    id text PRIMARY KEY CHECK (id ~ '^crd_[0-9a-z]{26}$'),
    holder text NOT NULL CHECK (holder ~ '^pty_[0-9a-z]{26}$'),
    controller text CHECK (controller ~ '^pty_[0-9a-z]{26}$' AND controller <> holder),
    connector text CHECK (connector ~ '^[a-z][a-z0-9_-]{0,39}$'),
    processor_ref text CHECK (char_length(processor_ref) BETWEEN 1 AND 64
        AND processor_ref !~ '[0-9]{13}'),
    last_four text CHECK (last_four ~ '^[0-9]{4}$'),
    scheme text CHECK (scheme ~ '^[a-z][a-z0-9_]{0,39}$'),
    kind text NOT NULL CHECK (kind IN ('debit', 'wallet', 'credit')),
    form text NOT NULL CHECK (form IN ('physical', 'virtual', 'single_use')),
    product_code text NOT NULL,
    design_code text NOT NULL,
    name_form text NOT NULL,
    funding_ref text NOT NULL,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    expiry_month text CHECK (expiry_month ~ '^[0-9]{4}-(0[1-9]|1[0-2])$'),
    state text NOT NULL CHECK (state IN ('requested', 'approved', 'producing', 'sent', 'active',
        'frozen', 'blocked', 'replaced', 'cancelled', 'expired')),
    block_reason text CHECK (block_reason IN ('lost', 'stolen', 'risk', 'staff', 'issuer', 'not_me')),
    frozen_by text CHECK (frozen_by ~ '^pty_[0-9a-z]{26}$'),
    address_ref text,
    branch_code text,
    tracking_state text,
    tracking_ref text,
    replaces_id text REFERENCES cards.card (id),
    replaced_by_id text,
    activation_failures integer NOT NULL CHECK (activation_failures BETWEEN 0 AND 100),
    fee_minor bigint CHECK (fee_minor > 0),
    fee_state text NOT NULL CHECK (fee_state IN ('none', 'due', 'reserved', 'booked',
        'releasing', 'released')),
    reminded boolean NOT NULL,
    processor_position bigint NOT NULL CHECK (processor_position >= 0),
    state_unsent boolean NOT NULL,
    controls_unsent boolean NOT NULL,
    version bigint NOT NULL,
    created_ms bigint NOT NULL,
    sent_ms bigint,
    activated_ms bigint,
    closed_ms bigint,
    cause_id uuid NOT NULL,
    row_id uuid NOT NULL GENERATED ALWAYS AS (cards.row_of(id)) STORED UNIQUE,
    CHECK (state <> 'blocked' OR block_reason IS NOT NULL),
    CHECK (state <> 'frozen' OR frozen_by IS NOT NULL),
    CHECK (state NOT IN ('producing', 'sent', 'active', 'frozen', 'blocked')
        OR (processor_ref IS NOT NULL AND connector IS NOT NULL AND last_four IS NOT NULL)),
    CHECK (form = 'physical' OR state NOT IN ('producing', 'sent'))
);
SELECT kit.keep('cards.card', 'state');
CREATE UNIQUE INDEX card_processor_ref ON cards.card (connector, processor_ref);
CREATE INDEX card_holder ON cards.card (holder, id);
CREATE INDEX card_controller ON cards.card (controller, id) WHERE controller IS NOT NULL;
-- One replacement at a time for each card.
CREATE UNIQUE INDEX card_replacement ON cards.card (replaces_id)
    WHERE replaces_id IS NOT NULL AND state <> 'cancelled';
CREATE INDEX card_due ON cards.card (id) WHERE state IN ('requested', 'approved', 'sent')
    OR state_unsent OR controls_unsent OR fee_state IN ('reserved', 'releasing');
CREATE INDEX card_successor ON cards.card (replaces_id) WHERE replaces_id IS NOT NULL;
CREATE INDEX card_expiry ON cards.card (expiry_month) WHERE state IN ('active', 'frozen', 'blocked');

-- The states of §3.1, held against every writer.
CREATE FUNCTION cards.guard_card() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'requested' OR NEW.processor_ref IS NOT NULL
            OR NEW.activation_failures <> 0 THEN
            RAISE EXCEPTION 'a card begins requested' USING ERRCODE = 'WC003';
        END IF;
        NEW.version := 1;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.holder, NEW.controller, NEW.kind, NEW.form, NEW.funding_ref, NEW.currency,
        NEW.replaces_id, NEW.product_code) IS DISTINCT FROM (OLD.id, OLD.holder, OLD.controller,
        OLD.kind, OLD.form, OLD.funding_ref, OLD.currency, OLD.replaces_id, OLD.product_code)
        OR (OLD.processor_ref IS NOT NULL AND (NEW.processor_ref, NEW.connector, NEW.last_four)
            IS DISTINCT FROM (OLD.processor_ref, OLD.connector, OLD.last_four)) THEN
        RAISE EXCEPTION 'this of a card does not change' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.block_reason IN ('lost', 'stolen')
        AND NEW.block_reason IS DISTINCT FROM OLD.block_reason THEN
        RAISE EXCEPTION 'a lost or stolen card stays so' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
        ('requested', 'approved'), ('requested', 'cancelled'), ('approved', 'producing'),
        ('approved', 'active'), ('approved', 'cancelled'), ('producing', 'sent'),
        ('producing', 'cancelled'), ('sent', 'active'), ('sent', 'cancelled'),
        ('active', 'frozen'), ('frozen', 'active'), ('active', 'blocked'), ('frozen', 'blocked'),
        ('blocked', 'active'), ('active', 'replaced'), ('frozen', 'replaced'),
        ('blocked', 'replaced'), ('active', 'cancelled'), ('frozen', 'cancelled'),
        ('blocked', 'cancelled'), ('active', 'expired'), ('frozen', 'expired'),
        ('blocked', 'expired')) THEN
        RAISE EXCEPTION 'a card does not go from % to %', OLD.state, NEW.state
            USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'blocked' AND NEW.state = 'active' AND OLD.block_reason IN ('lost', 'stolen') THEN
        RAISE EXCEPTION 'a lost or stolen card never works again' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'requested' AND NEW.state = 'approved'
        AND NEW.fee_state NOT IN ('none', 'reserved') THEN
        RAISE EXCEPTION 'the fee is not reserved' USING ERRCODE = 'WC003';
    END IF;
    NEW.version := OLD.version + 1;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_card BEFORE INSERT OR UPDATE ON cards.card
    FOR EACH ROW EXECUTE FUNCTION cards.guard_card();
ALTER TABLE cards.card ENABLE ALWAYS TRIGGER guard_card;

CREATE TABLE cards.control (
    card_id text PRIMARY KEY REFERENCES cards.card (id),
    limit_payment bigint CHECK (limit_payment >= 0),
    limit_day bigint CHECK (limit_day >= 0),
    limit_month bigint CHECK (limit_month >= 0),
    -- Switches, categories, regions, shops, temporary permissions and waiting switch-ons.
    settings text NOT NULL CHECK (settings IS JSON OBJECT AND char_length(settings) <= 200000),
    version bigint NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('cards.control', 'state');

CREATE TABLE cards.authorisation (
    id uuid PRIMARY KEY,
    card_id text NOT NULL REFERENCES cards.card (id),
    connector text NOT NULL,
    processor_ref text NOT NULL CHECK (char_length(processor_ref) BETWEEN 1 AND 64),
    request_hash bytea NOT NULL CHECK (octet_length(request_hash) = 32),
    channel text NOT NULL,
    category text NOT NULL,
    country text NOT NULL,
    amount_minor bigint NOT NULL CHECK (amount_minor >= 0),
    amount_currency text NOT NULL,
    billing_minor bigint NOT NULL CHECK (billing_minor >= 0),
    currency text NOT NULL,
    reversed_minor bigint NOT NULL CHECK (reversed_minor BETWEEN 0 AND billing_minor),
    state text NOT NULL CHECK (state IN ('deciding', 'refused', 'held', 'cleared', 'reversed',
        'expired')),
    reason text,
    movement_id text,
    single_use boolean NOT NULL,
    day text NOT NULL,
    month text NOT NULL,
    deadline_ms bigint NOT NULL,
    decided_ms bigint NOT NULL,
    -- A hold that movement has not yet confirmed to be gone.
    void_unsent boolean NOT NULL,
    -- A repeat has been told yes, so a late first caller does not take the hold away.
    told boolean NOT NULL,
    cause_id uuid NOT NULL,
    UNIQUE (connector, processor_ref),
    CHECK (state <> 'held' OR movement_id IS NOT NULL),
    CHECK (state <> 'refused' OR reason IS NOT NULL)
);
SELECT kit.keep('cards.authorisation', 'state');
CREATE INDEX authorisation_card ON cards.authorisation (card_id, month, day);
CREATE INDEX authorisation_newest ON cards.authorisation (card_id, id);
CREATE INDEX authorisation_open ON cards.authorisation (id)
    WHERE state = 'deciding' OR void_unsent;
-- CRD-017: one approved authorisation for a single-use card, whoever writes.
CREATE UNIQUE INDEX authorisation_single_use ON cards.authorisation (card_id)
    WHERE single_use AND state <> 'refused';

-- The last word on whether money may be reserved: the card works, the limits of the card are not
-- passed, and the answer is in time. The lock on the card puts authorisations and freezes in
-- one order.
CREATE FUNCTION cards.guard_authorisation() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    card cards.card;
    control cards.control;
    spent_day numeric;
    spent_month numeric;
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state = 'refused' THEN
            RETURN NEW;
        ELSIF NEW.state <> 'deciding' OR NEW.reversed_minor <> 0 THEN
            RAISE EXCEPTION 'an authorisation begins undecided' USING ERRCODE = 'WC003';
        END IF;
        SELECT c.* INTO card FROM cards.card AS c WHERE c.id = NEW.card_id FOR UPDATE;
        IF card.state <> 'active' OR card.kind <> 'wallet' OR card.currency <> NEW.currency
            OR card.connector IS DISTINCT FROM NEW.connector
            OR NEW.single_use <> (card.form = 'single_use') THEN
            RAISE EXCEPTION 'this card takes no payment' USING ERRCODE = 'WC003';
        END IF;
        SELECT c.* INTO control FROM cards.control AS c WHERE c.card_id = NEW.card_id;
        SELECT coalesce(sum(a.billing_minor - a.reversed_minor)
                FILTER (WHERE a.day = NEW.day), 0),
            coalesce(sum(a.billing_minor - a.reversed_minor), 0)
        INTO spent_day, spent_month FROM cards.authorisation AS a
        WHERE a.card_id = NEW.card_id AND a.month = NEW.month AND a.state <> 'refused';
        IF NEW.billing_minor > control.limit_payment
            OR spent_day + NEW.billing_minor > control.limit_day
            OR spent_month + NEW.billing_minor > control.limit_month THEN
            RAISE EXCEPTION 'a limit of the card is passed' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.card_id, NEW.connector, NEW.processor_ref, NEW.request_hash, NEW.billing_minor,
        NEW.currency, NEW.day, NEW.month, NEW.single_use, NEW.deadline_ms) IS DISTINCT FROM
        (OLD.card_id, OLD.connector, OLD.processor_ref, OLD.request_hash, OLD.billing_minor,
        OLD.currency, OLD.day, OLD.month, OLD.single_use, OLD.deadline_ms)
        OR NEW.reversed_minor < OLD.reversed_minor THEN
        RAISE EXCEPTION 'this of an authorisation does not change' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('deciding', 'held'),
        ('deciding', 'refused'), ('held', 'cleared'), ('held', 'reversed'), ('held', 'expired'),
        ('expired', 'cleared')) THEN
        RAISE EXCEPTION 'an authorisation does not go from % to %', OLD.state, NEW.state
            USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'deciding' AND NEW.state = 'held' THEN
        SELECT c.* INTO card FROM cards.card AS c WHERE c.id = NEW.card_id FOR SHARE;
        IF card.state <> 'active'
            OR NEW.deadline_ms < extract(epoch FROM clock_timestamp()) * 1000 THEN
            RAISE EXCEPTION 'too late to approve' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_authorisation BEFORE INSERT OR UPDATE ON cards.authorisation
    FOR EACH ROW EXECUTE FUNCTION cards.guard_authorisation();
ALTER TABLE cards.authorisation ENABLE ALWAYS TRIGGER guard_authorisation;

-- CRD-044: one row for each reversal, so that each releases once.
CREATE TABLE cards.reversal (
    connector text NOT NULL,
    reversal_ref text NOT NULL CHECK (char_length(reversal_ref) BETWEEN 1 AND 64),
    authorisation_id uuid NOT NULL REFERENCES cards.authorisation (id),
    amount_minor bigint NOT NULL CHECK (amount_minor >= 0),
    sent boolean NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (connector, reversal_ref)
);
SELECT kit.keep('cards.reversal', 'state');
CREATE INDEX reversal_unsent ON cards.reversal (authorisation_id) WHERE NOT sent;

-- The first answer of every key. The content is kept as its hash only.
CREATE TABLE cards.request (
    caller text NOT NULL CHECK (char_length(caller) BETWEEN 1 AND 100),
    operation text NOT NULL,
    key text NOT NULL CHECK (char_length(key) = 36),
    content bytea NOT NULL CHECK (octet_length(content) = 32),
    -- Absent while a step outside is being taken.
    answer text,
    taken_ms bigint NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('cards.request', 'state');

-- Nobody else uses this key until the end of the transaction. NEW, SAME with the first answer,
-- BUSY, or KEY_REUSED.
CREATE FUNCTION cards.take_key(p_caller text, p_operation text, p_key text, p_content text,
    OUT outcome text, OUT first_answer text
) LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found cards.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7324, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM cards.request AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE
        WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content <> sha256(convert_to(p_content, 'UTF8')) THEN 'KEY_REUSED'
        WHEN found.answer IS NOT NULL THEN 'SAME'
        WHEN found.taken_ms > extract(epoch FROM clock_timestamp()) * 1000 - 60000 THEN 'BUSY'
        ELSE 'NEW' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END;
$$;
REVOKE ALL ON FUNCTION cards.take_key(text, text, text, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION cards.take_key(text, text, text, text) TO cards_write;

-- Orders the changes that count the cards of one person.
CREATE FUNCTION cards.lock_holder(p_holder text) RETURNS void
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    SELECT pg_advisory_xact_lock(7325, hashtext(p_holder));
$$;
REVOKE ALL ON FUNCTION cards.lock_holder(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION cards.lock_holder(text) TO cards_write;

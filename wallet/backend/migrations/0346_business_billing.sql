-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Invoices, credit notes, collections and the payments that name them (BUS-070 to BUS-083,
-- BUS-086). The role of the module only reads: every row is written by a function below, and
-- the guards hold what concerns money, numbers and sent documents.

CREATE FUNCTION business.today() RETURNS date
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT (transaction_timestamp() AT TIME ZONE 'UTC')::date;
$$;

CREATE TABLE business.invoice (
    id text PRIMARY KEY CHECK (id ~ '^inv_[0-9a-hjkmnp-tv-z]{26}$'),
    account_id text NOT NULL REFERENCES business.account (id),
    wallet_id text NOT NULL CHECK (wallet_id ~ '^wal_[0-9a-hjkmnp-tv-z]{26}$'),
    series text NOT NULL CHECK (length(series) BETWEEN 1 AND 100),
    number integer CHECK (number > 0),
    customer_ref text NOT NULL CHECK (customer_ref ~ '^(pty|xac)_[0-9a-hjkmnp-tv-z]{26}$'),
    lines jsonb NOT NULL CHECK (jsonb_typeof(lines) = 'array'
        AND jsonb_array_length(lines) BETWEEN 1 AND 200),
    currency text NOT NULL CHECK (currency ~ '^[A-Z0-9]{3,12}$'),
    net bigint NOT NULL CHECK (net >= 0),
    tax bigint NOT NULL CHECK (tax >= 0),
    gross bigint NOT NULL CHECK (gross > 0),
    paid bigint NOT NULL DEFAULT 0 CHECK (paid >= 0),
    credited bigint NOT NULL DEFAULT 0 CHECK (credited >= 0),
    due_date date NOT NULL,
    reference text,
    state text NOT NULL CHECK (state IN
        ('draft', 'sent', 'seen', 'partly_paid', 'paid', 'overdue', 'cancelled')),
    reminder_plan text,
    reminders_sent integer NOT NULL DEFAULT 0 CHECK (reminders_sent >= 0),
    link_hash bytea UNIQUE CHECK (length(link_hash) = 32),
    registration text NOT NULL DEFAULT 'none'
        CHECK (registration IN ('none', 'waiting', 'late', 'done')),
    authority jsonb,
    seen_at timestamptz,
    closed_at timestamptz,
    created_by text NOT NULL CHECK (created_by ~ '^pty_'),
    cause_id uuid NOT NULL,
    CONSTRAINT invoice_sum CHECK (net + tax = gross),
    CONSTRAINT invoice_credit CHECK (credited <= gross),
    CONSTRAINT invoice_number CHECK ((number IS NULL) = (reference IS NULL)),
    CONSTRAINT invoice_numbered CHECK (state IN ('draft', 'cancelled') OR number IS NOT NULL),
    CONSTRAINT invoice_draft CHECK (state <> 'draft' OR number IS NULL),
    CONSTRAINT invoice_paid CHECK (state IN ('draft', 'cancelled')
        OR (state = 'paid') = (paid + credited >= gross)),
    CONSTRAINT invoice_cancelled CHECK (state <> 'cancelled' OR paid = 0),
    UNIQUE (account_id, series, number)
);
CREATE INDEX invoice_list ON business.invoice (account_id, id);
CREATE INDEX invoice_state ON business.invoice (account_id, state, id);
CREATE INDEX invoice_due ON business.invoice (due_date)
    WHERE state IN ('sent', 'seen', 'partly_paid', 'overdue');
CREATE INDEX invoice_registration ON business.invoice (id) WHERE registration = 'late';
SELECT kit.keep('business.invoice', 'state');

-- The last number of each series of each company: invoices and credit notes apart.
CREATE TABLE business.series (
    account_id text NOT NULL REFERENCES business.account (id),
    kind text NOT NULL CHECK (kind IN ('invoice', 'credit')),
    series text NOT NULL,
    last integer NOT NULL CHECK (last > 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (account_id, kind, series)
);
SELECT kit.keep('business.series', 'state');

CREATE FUNCTION business.guard_series() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (TG_OP = 'INSERT' AND NEW.last <> 1) OR (TG_OP = 'UPDATE' AND NEW.last <> OLD.last + 1) THEN
        RAISE EXCEPTION 'numbers have no gap' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER series_guard BEFORE INSERT OR UPDATE ON business.series
    FOR EACH ROW EXECUTE FUNCTION business.guard_series();

CREATE TABLE business.credit_note (
    account_id text NOT NULL REFERENCES business.account (id),
    series text NOT NULL,
    number integer NOT NULL CHECK (number > 0),
    invoice_id text NOT NULL REFERENCES business.invoice (id),
    amount bigint NOT NULL CHECK (amount > 0),
    reason_ref text CHECK (reason_ref ~ '^nte_[0-9a-hjkmnp-tv-z]{26}$'),
    registration text NOT NULL CHECK (registration IN ('none', 'waiting', 'late', 'done')),
    authority jsonb,
    created_by text NOT NULL CHECK (created_by ~ '^pty_'),
    cause_id uuid NOT NULL,
    PRIMARY KEY (account_id, series, number)
);
CREATE INDEX credit_invoice ON business.credit_note (invoice_id);
SELECT kit.keep('business.credit_note', 'state');

CREATE TABLE business.collection (
    id uuid PRIMARY KEY,
    account_id text NOT NULL REFERENCES business.account (id),
    wallet_id text NOT NULL CHECK (wallet_id ~ '^wal_[0-9a-hjkmnp-tv-z]{26}$'),
    title_ref text NOT NULL CHECK (title_ref ~ '^nte_[0-9a-hjkmnp-tv-z]{26}$'),
    currency text NOT NULL CHECK (currency ~ '^[A-Z0-9]{3,12}$'),
    due_date date,
    state text NOT NULL CHECK (state IN ('open', 'closed', 'cancelled')),
    closed_by text CHECK (closed_by ~ '^pty_'),
    created_by text NOT NULL CHECK (created_by ~ '^pty_'),
    cause_id uuid NOT NULL
);
CREATE INDEX collection_list ON business.collection (account_id, id);
SELECT kit.keep('business.collection', 'state');

CREATE TABLE business.line (
    collection_id uuid NOT NULL REFERENCES business.collection (id),
    line integer NOT NULL CHECK (line > 0),
    account_id text NOT NULL REFERENCES business.account (id),
    payer_ref text NOT NULL CHECK (payer_ref ~ '^(pty|xac)_[0-9a-hjkmnp-tv-z]{26}$'),
    amount bigint NOT NULL CHECK (amount > 0),
    paid bigint NOT NULL DEFAULT 0 CHECK (paid >= 0),
    reference text NOT NULL,
    removed boolean NOT NULL DEFAULT false,
    reminders_sent integer NOT NULL DEFAULT 0,
    cause_id uuid NOT NULL,
    CONSTRAINT line_removed CHECK (NOT removed OR paid = 0),
    PRIMARY KEY (collection_id, line)
);
CREATE INDEX line_payer ON business.line (collection_id, payer_ref) WHERE NOT removed;
SELECT kit.keep('business.line', 'state');

-- One reference names one item of one company: what a payment can claim.
CREATE TABLE business.reference (
    account_id text NOT NULL REFERENCES business.account (id),
    reference text NOT NULL CHECK (reference ~ '^[0-9A-HJKMNP-TV-Z]{12}$'),
    invoice_id text UNIQUE REFERENCES business.invoice (id),
    collection_id uuid,
    line integer,
    cause_id uuid NOT NULL,
    PRIMARY KEY (account_id, reference),
    CONSTRAINT reference_one CHECK ((invoice_id IS NULL) <> (collection_id IS NULL)
        AND (collection_id IS NULL) = (line IS NULL)),
    FOREIGN KEY (collection_id, line) REFERENCES business.line (collection_id, line)
);
SELECT kit.keep('business.reference', 'history');

-- Money that came to an account of a company, as the engine reports it.
CREATE TABLE business.payment (
    movement_id text PRIMARY KEY CHECK (movement_id ~ '^mov_[0-9a-hjkmnp-tv-z]{26}$'),
    account_id text NOT NULL REFERENCES business.account (id),
    wallet_id text NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL,
    reference text CHECK (length(reference) <= 100),
    received_at timestamptz NOT NULL,
    invoice_id text REFERENCES business.invoice (id),
    collection_id uuid,
    line integer,
    matched_by text CHECK (matched_by ~ '^pty_'),
    returned_at timestamptz,
    return_reason text CHECK (length(return_reason) <= 100),
    cause_id uuid NOT NULL,
    CONSTRAINT payment_one CHECK (invoice_id IS NULL OR collection_id IS NULL),
    FOREIGN KEY (collection_id, line) REFERENCES business.line (collection_id, line)
);
CREATE INDEX payment_unmatched ON business.payment (account_id, movement_id)
    WHERE invoice_id IS NULL AND collection_id IS NULL AND returned_at IS NULL;
CREATE INDEX payment_invoice ON business.payment (invoice_id);
CREATE INDEX payment_line ON business.payment (collection_id, line);
CREATE INDEX account_wallets ON business.account USING gin (wallet_ids);
SELECT kit.keep('business.payment', 'state');

CREATE FUNCTION business.guard_payment() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND ((NEW.movement_id, NEW.account_id, NEW.wallet_id, NEW.amount,
        NEW.currency, NEW.reference, NEW.received_at) IS DISTINCT FROM (OLD.movement_id,
        OLD.account_id, OLD.wallet_id, OLD.amount, OLD.currency, OLD.reference, OLD.received_at)
        OR (coalesce(OLD.invoice_id, OLD.collection_id::text) IS NOT NULL
            AND (NEW.invoice_id, NEW.collection_id, NEW.line)
                IS DISTINCT FROM (OLD.invoice_id, OLD.collection_id, OLD.line))
        OR (OLD.returned_at IS NOT NULL AND NEW.returned_at IS DISTINCT FROM OLD.returned_at)) THEN
        RAISE EXCEPTION 'a payment counts once' USING ERRCODE = 'WC003';
    END IF;
    IF (NEW.invoice_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM business.invoice i
            WHERE i.id = NEW.invoice_id AND i.account_id = NEW.account_id
            AND i.currency = NEW.currency AND i.number IS NOT NULL))
        OR (NEW.collection_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM business.collection c
            WHERE c.id = NEW.collection_id AND c.account_id = NEW.account_id
            AND c.currency = NEW.currency)) THEN
        RAISE EXCEPTION 'payment of another company or currency' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER payment_guard BEFORE INSERT OR UPDATE ON business.payment
    FOR EACH ROW EXECUTE FUNCTION business.guard_payment();

CREATE FUNCTION business.received(p_invoice text) RETURNS bigint
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(sum(p.amount), 0)::bigint FROM business.payment p
    WHERE p.invoice_id = p_invoice AND p.returned_at IS NULL;
$$;

CREATE FUNCTION business.received_line(p_collection uuid, p_line integer) RETURNS bigint
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(sum(p.amount), 0)::bigint FROM business.payment p
    WHERE p.collection_id = p_collection AND p.line = p_line AND p.returned_at IS NULL;
$$;

CREATE FUNCTION business.guard_invoice() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'draft' OR NEW.paid <> 0 OR NEW.credited <> 0 THEN
            RAISE EXCEPTION 'invoice begins as a draft' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id <> OLD.id OR NEW.account_id <> OLD.account_id OR NEW.wallet_id <> OLD.wallet_id
        OR (OLD.state <> 'draft' AND (NEW.series, NEW.number, NEW.customer_ref, NEW.lines,
            NEW.currency, NEW.net, NEW.tax, NEW.gross, NEW.due_date, NEW.reference)
            IS DISTINCT FROM (OLD.series, OLD.number, OLD.customer_ref, OLD.lines,
            OLD.currency, OLD.net, OLD.tax, OLD.gross, OLD.due_date, OLD.reference)) THEN
        RAISE EXCEPTION 'a sent invoice is fixed' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.number IS DISTINCT FROM OLD.number AND NOT (NEW.state = 'sent' AND EXISTS (
        SELECT 1 FROM business.series s WHERE s.account_id = NEW.account_id
        AND s.kind = 'invoice' AND s.series = NEW.series AND s.last = NEW.number)) THEN
        RAISE EXCEPTION 'number is given at sending' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND NOT (CASE OLD.state
        WHEN 'draft' THEN NEW.state IN ('sent', 'cancelled')
        WHEN 'cancelled' THEN false
        WHEN 'paid' THEN NEW.state IN ('sent', 'seen', 'partly_paid', 'overdue')
        ELSE NEW.state IN ('sent', 'seen', 'partly_paid', 'overdue', 'paid', 'cancelled') END) THEN
        RAISE EXCEPTION 'invoice state' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.paid <> business.received(NEW.id) THEN
        RAISE EXCEPTION 'paid is what was received' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.credited <> (SELECT coalesce(sum(c.amount), 0) FROM business.credit_note c
        WHERE c.invoice_id = NEW.id) THEN
        RAISE EXCEPTION 'credited is what the notes say' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER invoice_guard BEFORE INSERT OR UPDATE ON business.invoice
    FOR EACH ROW EXECUTE FUNCTION business.guard_invoice();

CREATE FUNCTION business.guard_line() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.paid <> 0 THEN
            RAISE EXCEPTION 'line begins unpaid' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.reference <> OLD.reference OR NEW.account_id <> OLD.account_id
        OR (OLD.removed AND NOT NEW.removed) OR (OLD.paid > 0 AND (NEW.payer_ref, NEW.amount,
            NEW.removed) IS DISTINCT FROM (OLD.payer_ref, OLD.amount, OLD.removed)) THEN
        RAISE EXCEPTION 'a paid line is fixed' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.paid <> business.received_line(NEW.collection_id, NEW.line) THEN
        RAISE EXCEPTION 'paid is what was received' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER line_guard BEFORE INSERT OR UPDATE ON business.line
    FOR EACH ROW EXECUTE FUNCTION business.guard_line();

CREATE FUNCTION business.guard_collection() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'open' THEN
            RAISE EXCEPTION 'collection begins open' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    -- Cancelled is final; closed opens again only where a payment came back.
    IF NEW.account_id <> OLD.account_id OR NEW.wallet_id <> OLD.wallet_id
        OR NEW.currency <> OLD.currency OR (NEW.state <> OLD.state AND NOT (
            (OLD.state = 'open' AND NEW.state = 'closed')
            OR (OLD.state = 'open' AND NEW.state = 'cancelled' AND NOT EXISTS (
                SELECT 1 FROM business.line l WHERE l.collection_id = NEW.id AND l.paid > 0))
            OR (OLD.state = 'closed' AND NEW.state = 'open' AND OLD.closed_by IS NULL))) THEN
        RAISE EXCEPTION 'collection state' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER collection_guard BEFORE INSERT OR UPDATE ON business.collection
    FOR EACH ROW EXECUTE FUNCTION business.guard_collection();

-- Reminders and news to payers that still have to leave: at most one of each a day.
CREATE TABLE business.notice (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    kind text NOT NULL CHECK (kind IN ('reminder', 'changed')),
    invoice_id text REFERENCES business.invoice (id),
    collection_id uuid,
    line integer,
    day date NOT NULL,
    done boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL,
    CONSTRAINT notice_one CHECK ((invoice_id IS NULL) <> (collection_id IS NULL)),
    FOREIGN KEY (collection_id, line) REFERENCES business.line (collection_id, line)
);
CREATE UNIQUE INDEX notice_invoice_day ON business.notice (invoice_id, day)
    WHERE kind = 'reminder';
CREATE UNIQUE INDEX notice_line_day ON business.notice (collection_id, line, day)
    WHERE kind = 'reminder';
CREATE INDEX notice_open ON business.notice (day, id) WHERE NOT done;
SELECT kit.keep('business.notice', 'state');

REVOKE INSERT, UPDATE, DELETE ON business.invoice, business.series, business.credit_note,
    business.collection, business.line, business.reference, business.payment, business.notice
    FROM business_write;

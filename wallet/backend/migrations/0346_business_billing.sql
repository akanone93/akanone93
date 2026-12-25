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

-- Money comes into a wallet of the company, and a statement is of one.
CREATE FUNCTION business.own_wallet(p_account text, p_wallet text) RETURNS void
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM business.account a
        WHERE a.id = p_account AND p_wallet = ANY (a.wallet_ids)) THEN
        RAISE EXCEPTION 'wallet of another company' USING ERRCODE = 'WC003';
    END IF;
END $$;

-- A payment taken back, also before it was booked: it is never booked after that.
CREATE TABLE business.returned (
    movement_id text PRIMARY KEY CHECK (movement_id ~ '^mov_[0-9a-hjkmnp-tv-z]{26}$'),
    cause_id uuid NOT NULL
);
SELECT kit.keep('business.returned', 'history');
REVOKE INSERT ON business.returned FROM business_write;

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

-- Statements, their delivery and the cash position (BUS-090 to BUS-093).
CREATE TABLE business.export (
    id uuid PRIMARY KEY,
    account_id text NOT NULL REFERENCES business.account (id),
    wallet_id text NOT NULL,
    from_date date NOT NULL,
    to_date date NOT NULL CHECK (to_date >= from_date AND to_date - from_date <= 366),
    format text NOT NULL CHECK (format IN ('camt053', 'mt940', 'csv', 'pdf')),
    content bytea,
    content_hash text CHECK (content_hash ~ '^[0-9a-f]{64}$'),
    size_bytes bigint CHECK (size_bytes > 0),
    created_by text NOT NULL CHECK (created_by ~ '^pty_'),
    cause_id uuid NOT NULL,
    CHECK ((content IS NULL) = (content_hash IS NULL) AND (content IS NULL) = (size_bytes IS NULL))
);
CREATE INDEX export_asked ON business.export (id) WHERE content IS NULL;
SELECT kit.keep('business.export', 'state');
-- Who fetched or received which statement (BUS-091).
CREATE TABLE business.download (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id text NOT NULL REFERENCES business.account (id),
    actor text NOT NULL CHECK (actor ~ '^(pty_|system$)'),
    subject uuid NOT NULL,
    from_date date NOT NULL, to_date date NOT NULL,
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL
);
CREATE INDEX download_account ON business.download (account_id, at);
SELECT kit.keep('business.download', 'history');
CREATE TABLE business.delivery (
    account_id text NOT NULL REFERENCES business.account (id),
    target text NOT NULL CHECK (target IN ('sftp', 'webhook')),
    id uuid NOT NULL,
    address_ref text NOT NULL CHECK (length(address_ref) BETWEEN 1 AND 100),
    key_ref text NOT NULL CHECK (length(key_ref) BETWEEN 1 AND 100),
    format text NOT NULL CHECK (format IN ('camt053', 'mt940', 'csv', 'pdf')),
    daily boolean NOT NULL,
    since date NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (account_id, target)
);
SELECT kit.keep('business.delivery', 'state');
CREATE TABLE business.delivery_run (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id text NOT NULL, target text NOT NULL,
    wallet_id text NOT NULL, day date NOT NULL,
    failing_since timestamptz, done_at timestamptz,
    told boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL,
    UNIQUE (account_id, target, wallet_id, day),
    FOREIGN KEY (account_id, target) REFERENCES business.delivery (account_id, target)
);
CREATE INDEX run_open ON business.delivery_run (account_id, target, wallet_id, day)
    WHERE done_at IS NULL;
SELECT kit.keep('business.delivery_run', 'state');
CREATE TABLE business.floor (
    account_id text PRIMARY KEY REFERENCES business.account (id),
    amount bigint CHECK (amount >= 0),
    currency text,
    set_by text NOT NULL CHECK (set_by ~ '^pty_'),
    cause_id uuid NOT NULL,
    CONSTRAINT floor_money CHECK ((amount IS NULL) = (currency IS NULL))
);
SELECT kit.keep('business.floor', 'state');
-- One warning a day and account.
CREATE TABLE business.warning (
    account_id text NOT NULL REFERENCES business.account (id),
    wallet_id text NOT NULL,
    day date NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (account_id, wallet_id, day)
);
SELECT kit.keep('business.warning', 'history');
REVOKE INSERT, UPDATE, DELETE ON business.export, business.download, business.delivery,
    business.delivery_run, business.floor, business.warning FROM business_write;
-- A delivery target opens the statements to an outside system: it is a change that two agree
-- on (BUS-015), and it starts only when that change is in force.
ALTER FUNCTION business.fits(text, text, text, jsonb) RENAME TO fits_before_delivery;
CREATE FUNCTION business.fits(p_account text, p_kind text, p_item text, p_payload jsonb)
RETURNS text LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF p_kind = 'technical_user' THEN
        RETURN 'OK';
    END IF;
    IF p_kind = 'delivery' THEN
        RETURN CASE WHEN EXISTS (SELECT 1 FROM business.account a
            WHERE a.id = p_account AND a.party_id = p_item) THEN 'OK' ELSE 'NOT_FOUND' END;
    END IF;
    RETURN business.fits_before_delivery(p_account, p_kind, p_item, p_payload);
END $$;
DO $$ DECLARE old text;
BEGIN
    SELECT pg_get_expr(c.conbin, c.conrelid) INTO old FROM pg_constraint c
    WHERE c.conrelid = 'business.change'::regclass AND c.conname = 'change_kind';
    ALTER TABLE business.change DROP CONSTRAINT change_kind;
    EXECUTE format('ALTER TABLE business.change ADD CONSTRAINT change_kind
        CHECK ((%s) OR kind IN (''delivery'', ''technical_user''))', old);
END $$;
CREATE FUNCTION business.apply_delivery() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO business.delivery AS d (account_id, target, id, address_ref, key_ref, format,
        daily, since)
    VALUES (NEW.account_id, NEW.payload ->> 'target', NEW.id, NEW.payload ->> 'address',
        NEW.payload ->> 'key', NEW.payload ->> 'format', (NEW.payload ->> 'daily')::boolean,
        (transaction_timestamp() AT TIME ZONE 'UTC')::date)
    ON CONFLICT (account_id, target) DO UPDATE SET id = excluded.id,
        address_ref = excluded.address_ref, key_ref = excluded.key_ref,
        format = excluded.format, daily = excluded.daily;
    RETURN NULL;
END $$;
CREATE TRIGGER change_delivery AFTER UPDATE ON business.change FOR EACH ROW
    WHEN (NEW.kind = 'delivery' AND NEW.state = 'applied' AND OLD.state = 'waiting')
    EXECUTE FUNCTION business.apply_delivery();
CREATE FUNCTION business.ask_export(p_id uuid, p_account text, p_wallet text, p_from date,
    p_to date, p_format text, p_actor text) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT business.own_wallet(p_account, p_wallet);
    WITH made AS (INSERT INTO business.export (id, account_id, wallet_id, from_date, to_date,
            format, created_by)
        SELECT p_id, p_account, p_wallet, p_from, p_to, p_format, p_actor
        WHERE p_to - p_from BETWEEN 0 AND 366 RETURNING 1)
    SELECT CASE WHEN EXISTS (SELECT 1 FROM made) THEN 'DONE' ELSE 'PERIOD' END;
$$;
CREATE FUNCTION business.export_made(p_id uuid, p_content bytea, p_hash text, p_size bigint)
RETURNS text LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE business.export SET content = p_content, content_hash = p_hash, size_bytes = p_size
    WHERE id = p_id AND content IS NULL;
    SELECT 'DONE';
$$;
CREATE FUNCTION business.fetched(p_id uuid, p_actor text) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO business.download (account_id, actor, subject, from_date, to_date)
    SELECT e.account_id, p_actor, e.id, e.from_date, e.to_date FROM business.export e
    WHERE e.id = p_id;
    SELECT 'DONE';
$$;
-- A run for every day after the start and every account, from the last one on: none is left out.
CREATE FUNCTION business.plan_deliveries() RETURNS integer
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH made AS (INSERT INTO business.delivery_run (account_id, target, wallet_id, day)
        SELECT d.account_id, d.target, w.wallet, g.day::date
        FROM business.delivery d
        JOIN business.account a ON a.id = d.account_id AND a.state = 'active'
        CROSS JOIN LATERAL unnest(a.wallet_ids) AS w(wallet)
        CROSS JOIN LATERAL generate_series(coalesce((SELECT max(r.day) + 1
                FROM business.delivery_run r WHERE r.account_id = d.account_id
                    AND r.target = d.target AND r.wallet_id = w.wallet), d.since)::timestamp,
            ((transaction_timestamp() AT TIME ZONE 'UTC')::date - 1)::timestamp,
            interval '1 day') AS g(day)
        WHERE d.daily
        ON CONFLICT DO NOTHING RETURNING 1)
    SELECT count(*)::integer FROM made;
$$;
-- What became of each attempt: done and recorded, or failing since the first failure.
CREATE FUNCTION business.delivered(p jsonb) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO business.download (account_id, actor, subject, from_date, to_date)
    SELECT r.account_id, 'system', r.id, r.day, r.day FROM business.delivery_run r
    JOIN jsonb_array_elements(p) AS e ON r.id = (e.value ->> 'id')::uuid
    WHERE (e.value ->> 'done')::boolean AND r.done_at IS NULL;
    UPDATE business.delivery_run r SET
        done_at = CASE WHEN (e.value ->> 'done')::boolean THEN transaction_timestamp() END,
        failing_since = coalesce(r.failing_since,
            CASE WHEN NOT (e.value ->> 'done')::boolean THEN transaction_timestamp() END),
        told = r.told OR (e.value ->> 'told')::boolean
    FROM jsonb_array_elements(p) AS e
    WHERE r.id = (e.value ->> 'id')::uuid AND r.done_at IS NULL;
    SELECT 'DONE';
$$;
CREATE FUNCTION business.set_floor(p_account text, p_amount bigint, p_currency text,
    p_actor text) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO business.floor AS f (account_id, amount, currency, set_by)
    VALUES (p_account, p_amount, p_currency, p_actor)
    ON CONFLICT (account_id) DO UPDATE SET amount = excluded.amount,
        currency = excluded.currency, set_by = excluded.set_by;
    SELECT business.note(p_account, p_actor, 'floor.set', p_account, NULL);
    SELECT 'DONE';
$$;
CREATE FUNCTION business.warn(p_account text, p_wallet text) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO business.warning (account_id, wallet_id, day)
    VALUES (p_account, p_wallet, (transaction_timestamp() AT TIME ZONE 'UTC')::date)
    ON CONFLICT DO NOTHING;
    RETURN FOUND;
END $$;
GRANT EXECUTE ON FUNCTION business.ask_export(uuid, text, text, date, date, text, text),
    business.export_made(uuid, bytea, text, bigint), business.fetched(uuid, text),
    business.plan_deliveries(), business.delivered(jsonb),
    business.set_floor(text, bigint, text, text), business.warn(text, text)
    TO business_write;

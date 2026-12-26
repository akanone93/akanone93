-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Payment files (BUS-030 to BUS-042). The role of the module reads; a file and its lines change
-- only through the functions here. A file is approved as one content and each line leads to at
-- most one movement: the container of a file is submitted under the ID of the file.

CREATE TABLE business.file (
    id text PRIMARY KEY CHECK (id ~ '^blk_[0-9a-hjkmnp-tv-z]{26}$'),
    account_id text NOT NULL REFERENCES business.account (id),
    creator_id text NOT NULL CHECK (creator_id ~ '^pty_'),
    kind text NOT NULL CHECK (kind IN ('suppliers', 'salaries', 'refunds', 'collections')),
    format text NOT NULL CHECK (format IN ('template_csv', 'spreadsheet_csv', 'pain001')),
    state text NOT NULL CHECK (state IN ('uploaded', 'rejected', 'checked', 'submitted',
        'approved', 'scheduled', 'executing', 'finished', 'stopped', 'discarded')),
    source_wallet text NOT NULL CHECK (source_wallet ~ '^wal_'),
    execute_on date,
    execution_day date,
    currency text CHECK (currency ~ '^[A-Z]{3}$'),
    number integer NOT NULL DEFAULT 0 CHECK (number >= 0),
    total_minor bigint NOT NULL DEFAULT 0 CHECK (total_minor >= 0),
    fee_minor bigint CHECK (fee_minor >= 0),
    content_hash text CHECK (content_hash ~ '^[0-9a-f]{64}$'),
    file_hash text NOT NULL CHECK (file_hash ~ '^[0-9a-f]{64}$'),
    items_hash text CHECK (items_hash ~ '^[0-9a-f]{64}$'),
    duplicate_reason text CHECK (duplicate_reason ~ '^nte_'),
    reason text CHECK (reason IN ('WLT-2161', 'WLT-2162', 'WLT-2165')),
    created_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', transaction_timestamp()),
    -- A copy takes lines of an earlier file: the failed ones, or all for the next one.
    copy_of text REFERENCES business.file (id),
    copy_failed boolean NOT NULL DEFAULT false,
    uncovered_told boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL,
    -- The key of the upload that made the file: it still answers once the upload is cleared.
    upload_caller text,
    upload_key text,
    CONSTRAINT file_copy CHECK (NOT copy_failed OR copy_of IS NOT NULL)
);
-- The failed lines of a file are paid again by one living copy (BUS-044).
CREATE UNIQUE INDEX file_repeat ON business.file (copy_of)
    WHERE copy_failed AND state NOT IN ('rejected', 'discarded');
CREATE UNIQUE INDEX file_upload_key ON business.file (upload_caller, upload_key)
    WHERE upload_key IS NOT NULL;
CREATE INDEX file_account ON business.file (account_id, id);
CREATE INDEX file_salaries ON business.file (account_id, source_wallet, created_at, id)
    WHERE kind = 'salaries' AND state = 'finished';
CREATE INDEX file_items ON business.file (account_id, items_hash, source_wallet);
SELECT kit.keep('business.file', 'state');

CREATE TABLE business.file_line (
    file_id text NOT NULL REFERENCES business.file (id),
    row_no integer NOT NULL CHECK (row_no > 0),
    target_id text CHECK (target_id ~ '^(xac|pty)_[0-9a-hjkmnp-tv-z]{26}$'),
    masked text CHECK (length(masked) <= 40),
    target_hash text CHECK (target_hash ~ '^[0-9a-f]{64}$'),
    amount_minor bigint CHECK (amount_minor > 0),
    reference_ref text CHECK (reference_ref ~ '^nte_'),
    note_ref text CHECK (note_ref ~ '^nte_'),
    codes text[] NOT NULL DEFAULT '{}' CHECK (codes <@ ARRAY['name_mismatch',
        'name_unavailable', 'account_invalid', 'amount_invalid', 'limit', 'duplicate_in_file',
        'paid_recently', 'details_differ', 'mandate_invalid', 'not_in_collection']),
    verdict text NOT NULL CHECK (verdict IN ('good', 'warning', 'faulty')),
    left_out boolean NOT NULL DEFAULT false,
    movement_id text CHECK (movement_id ~ '^mov_'),
    state text NOT NULL DEFAULT 'not_sent' CHECK (state IN ('not_sent', 'sending', 'pending',
        'completed', 'failed', 'refused', 'cancelled')),
    reason text CHECK (reason ~ '^WLT-[0-9]{4}$'),
    cause_id uuid NOT NULL,
    PRIMARY KEY (file_id, row_no),
    CONSTRAINT line_payable CHECK (verdict = 'faulty' OR (target_id IS NOT NULL
        AND target_hash IS NOT NULL AND amount_minor IS NOT NULL)),
    CONSTRAINT line_sent CHECK (state = 'not_sent' OR (NOT left_out AND verdict <> 'faulty'))
);
CREATE UNIQUE INDEX file_line_movement ON business.file_line (movement_id)
    WHERE movement_id IS NOT NULL;
-- What is still on its way: each result of a line asks whether it was the last.
CREATE INDEX file_line_open ON business.file_line (file_id) WHERE state IN ('sending', 'pending');
CREATE INDEX file_line_target ON business.file_line (target_hash, amount_minor);
SELECT kit.keep('business.file_line', 'state');

-- The parts of an upload, sealed. The bytes go when the check ends; the hashes stay.
CREATE TABLE business.upload (
    caller text NOT NULL,
    key text NOT NULL,
    meta jsonb NOT NULL,
    size_bytes bigint NOT NULL CHECK (size_bytes > 0),
    received bigint NOT NULL CHECK (received BETWEEN 0 AND size_bytes),
    parts integer NOT NULL CHECK (parts BETWEEN 0 AND 200),
    file_id text,
    cause_id uuid NOT NULL,
    -- When the last part came in.
    touched_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    PRIMARY KEY (caller, key)
);
CREATE INDEX upload_touched ON business.upload (touched_at);
CREATE INDEX upload_file ON business.upload (file_id);
SELECT kit.keep('business.upload', 'passing');
CREATE TABLE business.upload_part (
    caller text NOT NULL,
    key text NOT NULL,
    position integer NOT NULL CHECK (position >= 0),
    sealed bytea,
    digest text NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, key, position),
    FOREIGN KEY (caller, key) REFERENCES business.upload ON DELETE CASCADE
);
SELECT kit.keep('business.upload_part', 'passing');

CREATE FUNCTION business.guard_file() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'uploaded' THEN
            RAISE EXCEPTION 'file begins uploaded' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.account_id, NEW.creator_id, NEW.kind, NEW.source_wallet, NEW.file_hash,
        NEW.copy_of, NEW.copy_failed) IS DISTINCT FROM (OLD.id, OLD.account_id,
        OLD.creator_id, OLD.kind, OLD.source_wallet, OLD.file_hash, OLD.copy_of,
        OLD.copy_failed) THEN
        RAISE EXCEPTION 'file is fixed' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('uploaded', 'checked'),
        ('uploaded', 'rejected'), ('checked', 'submitted'), ('checked', 'discarded'),
        ('submitted', 'approved'), ('submitted', 'checked'), ('submitted', 'discarded'),
        ('approved', 'submitted'), ('approved', 'checked'), ('approved', 'executing'),
        ('approved', 'discarded'), ('approved', 'scheduled'), ('scheduled', 'executing'),
        ('scheduled', 'discarded'), ('scheduled', 'checked'), ('scheduled', 'submitted'),
        ('executing', 'finished'), ('executing', 'stopped')) THEN
        RAISE EXCEPTION 'file state' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state NOT IN ('uploaded', 'checked') AND (NEW.number, NEW.total_minor, NEW.currency,
        NEW.fee_minor, NEW.content_hash, NEW.items_hash) IS DISTINCT FROM (OLD.number,
        OLD.total_minor, OLD.currency, OLD.fee_minor, OLD.content_hash, OLD.items_hash) THEN
        RAISE EXCEPTION 'approved total is fixed' USING ERRCODE = 'WC003';
    END IF;
    -- Who may send a file of company software for approval is not decided: nobody does.
    IF NEW.state = 'submitted' AND OLD.state = 'checked' AND EXISTS (
        SELECT 1 FROM business.technical_user t WHERE t.party_id = NEW.creator_id) THEN
        RAISE EXCEPTION 'file of software' USING ERRCODE = 'WC003';
    END IF;
    -- The total that is approved is the total of the lines that are sent.
    IF NEW.state = 'submitted' AND OLD.state = 'checked' AND (NEW.content_hash IS NULL
        OR NEW.number = 0 OR EXISTS (SELECT 1 FROM business.file_line l WHERE l.file_id = NEW.id
            AND NOT l.left_out AND l.verdict = 'faulty')
        OR NOT EXISTS (SELECT 1 FROM business.file_line l
            WHERE l.file_id = NEW.id AND NOT l.left_out
            HAVING count(*) = NEW.number AND sum(l.amount_minor) = NEW.total_minor)) THEN
        RAISE EXCEPTION 'file is not ready' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'executing' AND OLD.state <> 'executing' AND NOT EXISTS (
        SELECT 1 FROM business.orders o WHERE o.content_id = NEW.id AND o.state = 'approved'
        AND o.release_started AND o.content_hash = NEW.content_hash AND o.kind = 'file'
        AND (o.account_id, o.wallet_id, o.currency)
            = (NEW.account_id, NEW.source_wallet, NEW.currency)
        AND o.amount_minor = NEW.total_minor) THEN
        RAISE EXCEPTION 'approvals are missing' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER file_guard BEFORE INSERT OR UPDATE ON business.file
    FOR EACH ROW EXECUTE FUNCTION business.guard_file();

CREATE FUNCTION business.guard_file_line() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    parent text;
BEGIN
    SELECT f.state INTO parent FROM business.file f WHERE f.id = NEW.file_id;
    IF TG_OP = 'INSERT' THEN
        IF parent <> 'uploaded' OR NEW.state <> 'not_sent' OR NEW.movement_id IS NOT NULL THEN
            RAISE EXCEPTION 'line is added at the check' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    -- A line is corrected only before the file is sent for approval (BUS-037).
    IF (NEW.file_id, NEW.row_no) IS DISTINCT FROM (OLD.file_id, OLD.row_no)
        OR ((NEW.target_id, NEW.target_hash, NEW.amount_minor, NEW.reference_ref)
            IS DISTINCT FROM (OLD.target_id, OLD.target_hash, OLD.amount_minor,
            OLD.reference_ref) AND NOT (parent = 'checked' AND OLD.state = 'not_sent')) THEN
        RAISE EXCEPTION 'line is fixed' USING ERRCODE = 'WC003';
    END IF;
    IF (NEW.left_out, NEW.verdict, NEW.codes) IS DISTINCT FROM
        (OLD.left_out, OLD.verdict, OLD.codes) AND parent <> 'checked' THEN
        RAISE EXCEPTION 'line changed after the approval' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND NOT ((OLD.state = 'not_sent' AND NEW.state = 'sending'
        AND parent = 'executing') OR (OLD.state = 'sending'
        AND NEW.state IN ('pending', 'completed', 'failed', 'refused'))
        OR (OLD.state = 'pending' AND NEW.state IN ('completed', 'failed', 'refused'))
        -- Stopped before it was sent (BUS-045); a line on its way only as movement says.
        OR (NEW.state = 'cancelled' AND ((OLD.state = 'not_sent'
            AND parent IN ('checked', 'submitted', 'approved', 'scheduled'))
            OR (OLD.state = 'sending' AND parent = 'executing')))) THEN
        RAISE EXCEPTION 'line state' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.movement_id IS NOT NULL AND NEW.movement_id IS DISTINCT FROM OLD.movement_id THEN
        RAISE EXCEPTION 'one movement for a line' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER file_line_guard BEFORE INSERT OR UPDATE ON business.file_line
    FOR EACH ROW EXECUTE FUNCTION business.guard_file_line();

-- A file follows its order in the same transaction, whoever changes the order.
CREATE FUNCTION business.file_follows_order() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE business.file f SET state = CASE NEW.state WHEN 'approved' THEN 'approved'
            WHEN 'waiting' THEN 'submitted' WHEN 'draft' THEN 'checked' ELSE 'discarded' END
    WHERE f.id = NEW.content_id AND f.account_id = NEW.account_id AND CASE NEW.state
        WHEN 'approved' THEN f.state = 'submitted'
        WHEN 'waiting' THEN f.state IN ('approved', 'scheduled')
        WHEN 'draft' THEN f.state IN ('submitted', 'approved', 'scheduled')
        WHEN 'declined' THEN f.state IN ('submitted', 'approved', 'scheduled')
        WHEN 'withdrawn' THEN f.state IN ('submitted', 'approved', 'scheduled')
        WHEN 'expired' THEN f.state = 'submitted'
        ELSE false END;
    RETURN NULL;
END $$;
CREATE TRIGGER order_file AFTER UPDATE ON business.orders FOR EACH ROW
    WHEN (NEW.kind = 'file' AND NEW.state <> OLD.state)
    EXECUTE FUNCTION business.file_follows_order();

-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Movements: quotes, movements and their states (MOV-001 to MOV-018). The table of states of
-- movement.md §3 stands here, and triggers that hold for every role, also for the owner of the
-- tables, refuse every other change (MOV-016, MOV-017). No role writes a table of this schema;
-- every change goes through a function that checks first.
SELECT kit.add_module('movement');
SELECT kit.add_part('engine', '{movement,pricing,wallet,ledger}', '{}');

CREATE FUNCTION movement.permitted(p_from text, p_to text) RETURNS boolean
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE SET search_path = pg_catalog, pg_temp AS $$
    SELECT (p_from, p_to) IN (
        ('received', 'checking'),
        ('checking', 'awaiting_approval'), ('checking', 'held'),
        ('checking', 'refused'), ('checking', 'authorised'),
        ('awaiting_approval', 'checking'), ('awaiting_approval', 'cancelled'),
        ('awaiting_approval', 'expired'),
        ('held', 'checking'), ('held', 'refused'),
        ('authorised', 'completed'), ('authorised', 'dispatched'), ('authorised', 'failed'),
        ('authorised', 'cancelled'), ('authorised', 'expired'),
        ('dispatched', 'pending'), ('dispatched', 'completed'), ('dispatched', 'failed'),
        ('pending', 'completed'), ('pending', 'failed'));
$$;

-- What the customer is asked to confirm. No name is kept: the content is written again from
-- these values when it is checked, and only its hash stands here.
CREATE TABLE movement.quote (
    id uuid PRIMARY KEY,
    movement_type text NOT NULL CHECK (movement_type ~ '^[a-z_]{1,40}$'),
    definition_version integer NOT NULL CHECK (definition_version > 0),
    party text NOT NULL CHECK (party ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    session_id uuid NOT NULL,
    device text NOT NULL,
    channel text NOT NULL CHECK (channel IN ('app')),
    source uuid NOT NULL,
    destination uuid NOT NULL CHECK (destination <> source),
    destination_party text NOT NULL,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    amount bigint NOT NULL CHECK (amount > 0),
    received bigint NOT NULL CHECK (received > 0),
    total bigint NOT NULL,
    fee bigint NOT NULL CHECK (fee >= 0),
    tax bigint NOT NULL CHECK (tax >= 0),
    charge_codes text[] NOT NULL,
    charge_amounts bigint[] NOT NULL,
    charge_payers text[] NOT NULL,
    approval_level text NOT NULL CHECK (approval_level IN ('approve', 'approve_plus')),
    content_hash bytea NOT NULL CHECK (octet_length(content_hash) = 32),
    created_ms bigint NOT NULL,
    expires_ms bigint NOT NULL CHECK (expires_ms > created_ms),
    cause_id uuid NOT NULL,
    -- What leaves is the amount with the charges of the payer; what arrives is the amount less
    -- the charges of the receiver. Every unit of the difference is a fee or a tax.
    CONSTRAINT quote_sums CHECK (total >= amount AND amount >= received
        AND total - received = fee + tax)
);
SELECT kit.keep('movement.quote', 'history');

CREATE TABLE movement.movement (
    id uuid PRIMARY KEY,
    reference text NOT NULL UNIQUE,
    movement_type text NOT NULL,
    definition_version integer NOT NULL,
    state text NOT NULL CHECK (state IN ('received', 'checking', 'awaiting_approval', 'held',
        'authorised', 'dispatched', 'pending', 'completed', 'refused', 'failed', 'cancelled',
        'expired')),
    reason text CHECK (reason ~ '^WLT-[0-9]{4}$'),
    principal text NOT NULL CHECK (length(principal) BETWEEN 1 AND 100),
    idempotency_key uuid NOT NULL,
    request_hash bytea NOT NULL CHECK (octet_length(request_hash) = 32),
    -- A quote is used once (MOV-003), and one approval carries one movement.
    quote_id uuid NOT NULL UNIQUE REFERENCES movement.quote (id),
    party text NOT NULL,
    device text NOT NULL,
    channel text NOT NULL,
    source uuid NOT NULL,
    destination uuid NOT NULL,
    destination_party text NOT NULL,
    currency text NOT NULL,
    amount bigint NOT NULL,
    received bigint NOT NULL,
    total bigint NOT NULL,
    fee bigint NOT NULL,
    tax bigint NOT NULL,
    charge_codes text[] NOT NULL,
    charge_amounts bigint[] NOT NULL,
    charge_payers text[] NOT NULL,
    approval_id uuid NOT NULL UNIQUE,
    approval_hash bytea NOT NULL CHECK (octet_length(approval_hash) = 32),
    note_ref uuid,
    hold_id uuid,
    created_ms bigint NOT NULL,
    final_ms bigint,
    etag bigint NOT NULL DEFAULT 1,
    cause_id uuid NOT NULL,
    CONSTRAINT movement_key UNIQUE (principal, idempotency_key),
    CONSTRAINT movement_reason CHECK ((reason IS NOT NULL) = (state IN ('refused', 'failed'))),
    CONSTRAINT movement_final CHECK ((final_ms IS NOT NULL)
        = (state IN ('completed', 'refused', 'failed', 'cancelled', 'expired'))),
    CONSTRAINT movement_completed_held CHECK (state <> 'completed' OR hold_id IS NOT NULL)
);
CREATE INDEX movement_repeat ON movement.movement (source, destination, amount, created_ms);
CREATE INDEX movement_open ON movement.movement (created_ms, id) WHERE state = 'received';
SELECT kit.keep('movement.movement', 'state');

CREATE TABLE movement.transition (
    movement_id uuid NOT NULL REFERENCES movement.movement (id),
    seq bigint NOT NULL,
    from_state text,
    to_state text NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (movement_id, seq)
);
SELECT kit.keep('movement.transition', 'history');

-- The names of the triggers put them before and after those of the kit.
CREATE FUNCTION movement.guard_row() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    q movement.quote%ROWTYPE;
    free text[] := '{state,reason,hold_id,final_ms,etag,cause_id}';
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'received' THEN
            RAISE EXCEPTION 'a movement begins as received' USING ERRCODE = 'check_violation';
        END IF;
        SELECT * INTO q FROM movement.quote WHERE id = NEW.quote_id;
        -- What was approved is what is posted.
        IF (NEW.movement_type, NEW.definition_version, NEW.party, NEW.device, NEW.channel,
                NEW.source, NEW.destination, NEW.destination_party, NEW.currency, NEW.amount,
                NEW.received, NEW.total, NEW.fee, NEW.tax, NEW.charge_codes,
                NEW.charge_amounts, NEW.charge_payers, NEW.approval_hash)
            IS DISTINCT FROM (q.movement_type, q.definition_version, q.party, q.device,
                q.channel, q.source, q.destination, q.destination_party, q.currency, q.amount,
                q.received, q.total, q.fee, q.tax, q.charge_codes, q.charge_amounts,
                q.charge_payers, q.content_hash)
        THEN
            RAISE EXCEPTION 'a movement is its quote' USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.state IN ('completed', 'refused', 'failed', 'cancelled', 'expired') THEN
        RAISE EXCEPTION 'a final movement does not change' USING ERRCODE = 'check_violation';
    END IF;
    IF to_jsonb(NEW) - free IS DISTINCT FROM to_jsonb(OLD) - free
        OR (OLD.hold_id IS NOT NULL AND NEW.hold_id IS DISTINCT FROM OLD.hold_id)
    THEN
        RAISE EXCEPTION 'this of a movement does not change' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.state <> OLD.state AND NOT movement.permitted(OLD.state, NEW.state) THEN
        RAISE EXCEPTION 'no such change of state: % to %', OLD.state, NEW.state
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER a_guard BEFORE INSERT OR UPDATE ON movement.movement
    FOR EACH ROW EXECUTE FUNCTION movement.guard_row();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER a_guard;

CREATE FUNCTION movement.note_state() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' OR NEW.state <> OLD.state THEN
        INSERT INTO movement.transition (movement_id, seq, from_state, to_state)
        VALUES (NEW.id, NEW.etag, CASE WHEN TG_OP = 'UPDATE' THEN OLD.state END, NEW.state);
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER a_note AFTER INSERT OR UPDATE ON movement.movement
    FOR EACH ROW EXECUTE FUNCTION movement.note_state();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER a_note;

REVOKE INSERT, UPDATE, DELETE ON movement.quote, movement.movement, movement.transition
    FROM movement_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;

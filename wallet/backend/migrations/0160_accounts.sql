-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Accounts view: links, history index, own notes, choices and documents. No balance here is
-- authoritative. Names, numbers and notes are sealed by the module; words are keyed hashes.
-- Class of advisory locks: 7316 (one key, one source, one party).

SELECT kit.add_module('accounts');
SELECT kit.add_part('accounts', '{accounts}', '{}');

CREATE TABLE accounts.link (
    row_id uuid PRIMARY KEY,
    party_id text NOT NULL,
    id text NOT NULL,
    kind text NOT NULL CHECK (kind IN ('wallet', 'bank_account', 'card', 'loan', 'savings', 'group')),
    -- For a bank account the keyed hash of the core reference, else the ID of the thing.
    ref text NOT NULL,
    ref_sealed bytea,
    held_as text NOT NULL CHECK (held_as IN ('owner', 'joint_holder', 'guardian', 'viewer')),
    relation_ref text,
    currency text NOT NULL CHECK (currency ~ '^[A-Z0-9]{3,12}$'),
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'limited', 'removed')),
    reason_class text,
    next_step text,
    limited_at timestamptz,
    number_sealed bytea,
    nickname_sealed bytea,
    position integer NOT NULL DEFAULT 0 CHECK (position >= 0),
    hidden boolean NOT NULL DEFAULT false,
    on_start boolean NOT NULL DEFAULT true,
    available bigint,
    booked bigint,
    read_at timestamptz,
    stale_told boolean NOT NULL DEFAULT false,
    complete_to timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    -- A reading is whole or absent: never a zero that nobody has given.
    CHECK ((available IS NULL) = (booked IS NULL) AND (booked IS NULL) = (read_at IS NULL)),
    CHECK ((kind = 'bank_account') = (ref_sealed IS NOT NULL))
);
CREATE UNIQUE INDEX link_live_id ON accounts.link (party_id, id) WHERE status <> 'removed';
CREATE UNIQUE INDEX link_live_ref ON accounts.link (party_id, kind, ref) WHERE status <> 'removed';
CREATE INDEX link_id ON accounts.link (id);
CREATE INDEX link_ref ON accounts.link (kind, ref);
CREATE INDEX link_relation ON accounts.link (relation_ref) WHERE relation_ref IS NOT NULL;
CREATE INDEX link_limited ON accounts.link (limited_at) WHERE status = 'limited';

-- Relations that have ended. An event that names one, however late, makes no link.
CREATE TABLE accounts.ended_relation (
    relation_ref text PRIMARY KEY,
    cause_id uuid NOT NULL
);
SELECT kit.keep('accounts.ended_relation', 'history');

-- The last status of every source, whether it has a link yet or not.
CREATE TABLE accounts.source (
    kind text NOT NULL,
    ref text NOT NULL,
    status text NOT NULL CHECK (status IN ('active', 'limited')),
    reason_class text,
    next_step text,
    status_at timestamptz NOT NULL,
    limited_at timestamptz,
    cause_id uuid NOT NULL,
    PRIMARY KEY (kind, ref),
    CHECK (num_nonnulls(reason_class, next_step, limited_at)
        = CASE status WHEN 'limited' THEN 3 ELSE 0 END)
);

-- An older event changes nothing; of two of one time the limiting one counts.
CREATE FUNCTION accounts.guard_source() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.kind <> OLD.kind OR NEW.ref <> OLD.ref OR NEW.status_at < OLD.status_at
        OR (NEW.status_at = OLD.status_at AND OLD.status = 'limited' AND NEW.status = 'active') THEN
        RAISE EXCEPTION 'an older or weaker status changes nothing' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON accounts.source
    FOR EACH ROW EXECUTE FUNCTION accounts.guard_source();
SELECT kit.keep('accounts.source', 'state');

CREATE FUNCTION accounts.guard_link() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.status = 'removed' THEN
            RAISE EXCEPTION 'a link does not begin removed' USING ERRCODE = 'WC003';
        END IF;
        IF EXISTS (SELECT FROM accounts.ended_relation AS r
                WHERE r.relation_ref = NEW.relation_ref) THEN
            RAISE EXCEPTION 'the relation has ended' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.status = 'removed' OR NEW.party_id <> OLD.party_id OR NEW.id <> OLD.id
        OR NEW.kind <> OLD.kind OR NEW.ref <> OLD.ref OR NEW.held_as <> OLD.held_as
        OR NEW.currency <> OLD.currency OR NEW.relation_ref IS DISTINCT FROM OLD.relation_ref THEN
        RAISE EXCEPTION 'this link cannot change so' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.status = 'active' AND EXISTS (SELECT FROM accounts.source AS s
            WHERE s.kind = NEW.kind AND s.ref = NEW.ref AND s.status = 'limited') THEN
        RAISE EXCEPTION 'the source of this link is limited' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON accounts.link
    FOR EACH ROW EXECUTE FUNCTION accounts.guard_link();
SELECT kit.keep('accounts.link', 'state');

CREATE TABLE accounts.entry (
    id uuid PRIMARY KEY,
    link uuid NOT NULL REFERENCES accounts.link (row_id),
    movement_id text,
    source_ref text NOT NULL,
    network_ref text,
    direction text NOT NULL CHECK (direction IN ('in', 'out')),
    amount bigint NOT NULL CHECK (amount >= 0),
    fee bigint CHECK (fee >= 0),
    tax bigint CHECK (tax >= 0),
    state text NOT NULL
        CHECK (state IN ('pending', 'completed', 'failed', 'returned', 'reversed', 'refunded')),
    type text NOT NULL,
    category text NOT NULL DEFAULT 'other',
    counterparty_ref text,
    merchant_category text,
    biller_kind text,
    label_key text,
    taken_over boolean NOT NULL DEFAULT false,
    source_system text,
    booked_at timestamptz,
    created_at timestamptz NOT NULL,
    sort_at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    -- History taken over has its own references, so it never hides a live entry.
    UNIQUE (link, source_ref, taken_over),
    CHECK (taken_over = (source_system IS NOT NULL)),
    CHECK (NOT taken_over OR movement_id IS NULL),
    CHECK (state = 'pending' OR state = 'failed' OR booked_at IS NOT NULL)
);
CREATE UNIQUE INDEX entry_movement ON accounts.entry (link, movement_id, direction)
    WHERE movement_id IS NOT NULL;
CREATE UNIQUE INDEX entry_network ON accounts.entry (link, network_ref, direction)
    WHERE network_ref IS NOT NULL;
CREATE INDEX entry_by_movement ON accounts.entry (movement_id) WHERE movement_id IS NOT NULL;
CREATE INDEX entry_order ON accounts.entry (link, (state = 'pending'), sort_at, id);

-- A final state is never replaced by an earlier one, and history taken over never changes.
CREATE FUNCTION accounts.guard_entry() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.taken_over OR NEW.link <> OLD.link OR NEW.amount <> OLD.amount
        OR NEW.direction <> OLD.direction OR NEW.taken_over <> OLD.taken_over
        OR (OLD.movement_id IS NOT NULL AND NEW.movement_id IS DISTINCT FROM OLD.movement_id)
        OR (NEW.state <> OLD.state AND NOT (OLD.state = 'pending'
            OR (OLD.state = 'completed' AND NEW.state IN ('returned', 'reversed', 'refunded'))))
        THEN
        RAISE EXCEPTION 'this entry cannot change so' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON accounts.entry
    FOR EACH ROW EXECUTE FUNCTION accounts.guard_entry();
SELECT kit.keep('accounts.entry', 'passing');

CREATE TABLE accounts.note (
    entry_id uuid NOT NULL REFERENCES accounts.entry (id) ON DELETE CASCADE,
    party_id text NOT NULL,
    note bytea,
    payee_name bytea,
    -- The source reference under which the name is sealed.
    payee_from text,
    cause_id uuid NOT NULL,
    PRIMARY KEY (entry_id, party_id)
);
SELECT kit.keep('accounts.note', 'passing');

CREATE TABLE accounts.term (
    party_id text NOT NULL,
    hash bytea NOT NULL CHECK (octet_length(hash) = 32),
    source text NOT NULL CHECK (source IN ('note', 'payee')),
    entry_id uuid NOT NULL REFERENCES accounts.entry (id) ON DELETE CASCADE,
    cause_id uuid NOT NULL,
    PRIMARY KEY (party_id, hash, entry_id, source)
);
CREATE INDEX term_entry ON accounts.term (entry_id);
SELECT kit.keep('accounts.term', 'passing');

CREATE TABLE accounts.older (
    link uuid NOT NULL REFERENCES accounts.link (row_id),
    ready boolean NOT NULL DEFAULT false,
    tried_at timestamptz,
    cause_id uuid NOT NULL,
    PRIMARY KEY (link)
);
CREATE INDEX older_waiting ON accounts.older (tried_at NULLS FIRST, link) WHERE NOT ready;
SELECT kit.keep('accounts.older', 'passing');

CREATE TABLE accounts.preference (
    party_id text PRIMARY KEY,
    amounts_hidden boolean NOT NULL DEFAULT false,
    start_sections jsonb NOT NULL DEFAULT '[]',
    quick_actions jsonb NOT NULL DEFAULT '[]',
    widget_amounts boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL
);
SELECT kit.keep('accounts.preference', 'state');

CREATE TABLE accounts.document (
    id text PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('statement', 'receipt', 'account_proof',
        'balance_certificate')),
    party_id text NOT NULL,
    account_id text NOT NULL,
    movement_id text,
    language text NOT NULL,
    format text NOT NULL CHECK (format IN ('pdf', 'csv', 'picture')),
    -- What stands on the document, and nothing else.
    content jsonb NOT NULL,
    token_hash bytea NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    token_sealed bytea NOT NULL,
    short_code text NOT NULL UNIQUE CHECK (short_code ~ '^[0-9A-Z]{10}$'),
    created_at timestamptz NOT NULL,
    cause_id uuid NOT NULL
);
CREATE UNIQUE INDEX document_receipt ON accounts.document (party_id, movement_id, language)
    WHERE kind = 'receipt';
CREATE INDEX document_account ON accounts.document (party_id, account_id, created_at, id);
SELECT kit.keep('accounts.document', 'history');

-- Verifications of the last minute, counted by the clock of the database.
CREATE TABLE accounts.verify_count (
    minute timestamptz PRIMARY KEY,
    count integer NOT NULL CHECK (count > 0),
    cause_id uuid NOT NULL
);
SELECT kit.keep('accounts.verify_count', 'passing');

CREATE TABLE accounts.request (
    caller text NOT NULL CHECK (caller ~ '^[A-Za-z0-9_.:-]{1,100}$'),
    operation text NOT NULL CHECK (operation ~ '^[A-Za-z]{1,40}$'),
    key uuid NOT NULL,
    -- Hashes only: a request can hold a number or a note of a person.
    content text NOT NULL CHECK (content ~ '^[0-9a-f]{64}$'),
    answer bytea NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('accounts.request', 'history');

CREATE FUNCTION accounts.take_key(
    p_caller text, p_operation text, p_key uuid, p_content text,
    OUT outcome text, OUT first_answer bytea
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found accounts.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7316, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM accounts.request AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content = p_content THEN 'SAME' ELSE 'KEY_REUSED' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END;
$$;

-- A link as the module reads it.
CREATE FUNCTION accounts.shown(l accounts.link) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('row', l.row_id, 'party', l.party_id, 'id', l.id, 'kind', l.kind, 'ref', l.ref, 'sealed', encode(l.ref_sealed, 'hex'), 'held_as', l.held_as, 'currency', l.currency, 'status', l.status, 'reason', l.reason_class, 'step', l.next_step, 'number', encode(l.number_sealed, 'hex'), 'nickname', encode(l.nickname_sealed, 'hex'), 'position', l.position, 'hidden', l.hidden, 'on_start', l.on_start, 'available', l.available, 'booked', l.booked, 'read_at', (extract(epoch FROM l.read_at) * 1000)::bigint, 'stale_told', l.stale_told, 'complete_to', (extract(epoch FROM l.complete_to) * 1000)::bigint);
$$;

-- Makes a link, or finds the live one of the same party and source (at once from two callers).
-- No link is made on an ended relation or again for a source that was closed. A new link takes
-- the last status of its source, which the lock of the source keeps still.
CREATE FUNCTION accounts.make_link(p jsonb, OUT link jsonb, OUT made boolean)
LANGUAGE plpgsql SECURITY INVOKER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found uuid;
    known accounts.source;
BEGIN
    made := false;
    IF p->>'relation' IS NOT NULL THEN
        PERFORM pg_advisory_xact_lock(7316, hashtext('relation ' || (p->>'relation')));
        IF EXISTS (SELECT FROM accounts.ended_relation AS r
                WHERE r.relation_ref = p->>'relation') THEN
            RETURN;
        END IF;
    END IF;
    PERFORM pg_advisory_xact_lock(7316, hashtext((p->>'kind') || ' ' || (p->>'ref')));
    SELECT l.row_id INTO found FROM accounts.link AS l WHERE l.party_id = p->>'party'
        AND l.kind = p->>'kind' AND l.ref = p->>'ref' AND l.status <> 'removed';
    IF found IS NULL THEN
        IF EXISTS (SELECT FROM accounts.link AS l WHERE l.kind = p->>'kind' AND l.ref = p->>'ref'
                AND l.party_id = p->>'party' AND l.reason_class = 'closed') THEN
            RETURN;
        END IF;
        SELECT c.* INTO known FROM accounts.source AS c
            WHERE c.kind = p->>'kind' AND c.ref = p->>'ref';
        found := (p->>'row')::uuid;
        made := true;
        INSERT INTO accounts.link (row_id, party_id, id, kind, ref, held_as, relation_ref,
            currency, status, reason_class, next_step, limited_at, position, complete_to)
        VALUES (found, p->>'party', p->>'id', p->>'kind', p->>'ref', p->>'held_as',
            p->>'relation', p->>'currency', coalesce(known.status, 'active'), known.reason_class,
            known.next_step, known.limited_at,
            (SELECT count(*) FROM accounts.link AS o WHERE o.party_id = p->>'party'),
            -- Nothing is known yet: the first list builds the index from the sources.
            timestamptz 'epoch');
    END IF;
    SELECT accounts.shown(l) INTO link FROM accounts.link AS l WHERE l.row_id = found;
END;
$$;

-- A relation ended: it is noted for good and the links on it are removed.
CREATE FUNCTION accounts.end_relation(p_relation text) RETURNS SETOF text
LANGUAGE plpgsql SECURITY INVOKER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7316, hashtext('relation ' || p_relation));
    INSERT INTO accounts.ended_relation (relation_ref) VALUES (p_relation)
    ON CONFLICT (relation_ref) DO NOTHING;
    RETURN QUERY UPDATE accounts.link AS l SET status = 'removed'
        WHERE l.relation_ref = p_relation AND l.status <> 'removed'
        RETURNING jsonb_build_object('party', l.party_id, 'id', l.id, 'kind', l.kind,
            'row', l.row_id)::text;
END;
$$;

-- The status of a source: kept for the source and written on every link of it. An older event
-- changes nothing; of two of one time the limiting one counts, and `closed` before any other. The
-- time a source has been limited starts anew when it becomes closed.
CREATE FUNCTION accounts.set_status(p_kind text, p_ref text, p_status text, p_class text,
    p_step text, p_at bigint) RETURNS bigint
LANGUAGE plpgsql SECURITY INVOKER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    moment timestamptz := timestamptz 'epoch' + p_at * interval '1 millisecond';
    changed bigint;
BEGIN
    PERFORM pg_advisory_xact_lock(7316, hashtext(p_kind || ' ' || p_ref));
    INSERT INTO accounts.source AS s (kind, ref, status, reason_class, next_step, status_at,
        limited_at)
    VALUES (p_kind, p_ref, p_status, p_class, p_step, moment,
        CASE WHEN p_status = 'limited' THEN transaction_timestamp() END)
    ON CONFLICT (kind, ref) DO UPDATE SET status = excluded.status,
        reason_class = excluded.reason_class, next_step = excluded.next_step,
        status_at = excluded.status_at, limited_at = CASE WHEN excluded.status = 'limited'
            AND s.status = 'limited' AND (s.reason_class = 'closed')
                = (excluded.reason_class = 'closed') THEN s.limited_at
            ELSE excluded.limited_at END
    WHERE s.status_at < excluded.status_at OR (s.status_at = excluded.status_at
        AND excluded.status = 'limited' AND s.reason_class IS DISTINCT FROM 'closed');
    IF NOT FOUND THEN
        RETURN 0;
    END IF;
    UPDATE accounts.link AS l SET status = s.status, reason_class = s.reason_class,
        next_step = s.next_step, limited_at = s.limited_at
    FROM accounts.source AS s
    WHERE s.kind = p_kind AND s.ref = p_ref AND l.kind = p_kind AND l.ref = p_ref
        AND l.status <> 'removed';
    GET DIAGNOSTICS changed = ROW_COUNT;
    RETURN changed;
END;
$$;

-- Takes entries of one source into every link of it. A known entry (same source reference,
-- movement or network reference) is not made again, and its state only moves forward.
-- Answers the entries that are new or have changed their state.
CREATE FUNCTION accounts.see_entries(p_kind text, p_ref text, p_items jsonb)
RETURNS jsonb
LANGUAGE plpgsql SECURITY INVOKER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target record;
    item jsonb;
    old accounts.entry;
    fresh uuid;
    moment timestamptz;
    made timestamptz;
    wanted text;
    told jsonb := '[]';
BEGIN
    PERFORM pg_advisory_xact_lock(7316, hashtext(p_kind || ' ' || p_ref));
    FOR target IN SELECT l.row_id, l.id, l.party_id, l.currency FROM accounts.link AS l
        WHERE l.kind = p_kind AND l.ref = p_ref AND l.status <> 'removed' ORDER BY l.row_id
    LOOP
        FOR item IN SELECT value FROM jsonb_array_elements(p_items) LOOP
            CONTINUE WHEN item->>'currency' <> target.currency;
            wanted := item->>'state';
            moment := timestamptz 'epoch' + (item->>'booked_at')::bigint * interval '1 millisecond';
            made := timestamptz 'epoch' + (item->>'created_at')::bigint * interval '1 millisecond';
            SELECT e.* INTO old FROM accounts.entry AS e WHERE e.link = target.row_id
                AND e.taken_over = (item->>'source_system' IS NOT NULL)
                AND (e.source_ref = item->>'source_ref'
                    OR (NOT e.taken_over AND e.direction = item->>'direction'
                        AND (e.movement_id = item->>'movement_id'
                            OR e.network_ref = item->>'network_ref')))
                ORDER BY (e.source_ref = item->>'source_ref') DESC, e.id LIMIT 1;
            IF old.id IS NULL THEN
                fresh := (item->>'id')::uuid;
                IF EXISTS (SELECT FROM accounts.entry AS e WHERE e.id = fresh) THEN
                    fresh := md5((item->>'id') || target.row_id::text)::uuid;
                END IF;
                INSERT INTO accounts.entry (id, link, movement_id, source_ref, network_ref,
                    direction, amount, fee, tax, state, type, counterparty_ref,
                    merchant_category, biller_kind, label_key, taken_over, source_system,
                    booked_at, created_at, sort_at)
                VALUES (fresh, target.row_id, item->>'movement_id', item->>'source_ref',
                    item->>'network_ref', item->>'direction', (item->>'amount')::bigint,
                    (item->>'fee')::bigint, (item->>'tax')::bigint, wanted, item->>'type',
                    item->>'counterparty_ref', item->>'merchant_category', item->>'biller_kind',
                    item->>'label_key', item->>'source_system' IS NOT NULL,
                    item->>'source_system', moment, made, coalesce(moment, made));
            ELSE
                fresh := old.id;
                CONTINUE WHEN old.taken_over OR (item->>'source_system') IS NOT NULL;
                -- An older state changes nothing.
                IF NOT (old.state = 'pending' OR (old.state = 'completed'
                        AND wanted IN ('returned', 'reversed', 'refunded'))) THEN
                    wanted := old.state;
                END IF;
                UPDATE accounts.entry AS e SET
                    state = wanted,
                    -- A reference that another entry already has stays with that one.
                    movement_id = coalesce(e.movement_id, (SELECT item->>'movement_id'
                        WHERE NOT EXISTS (SELECT FROM accounts.entry AS o WHERE o.link = e.link
                            AND o.movement_id = item->>'movement_id'
                            AND o.direction = e.direction))),
                    network_ref = coalesce(e.network_ref, (SELECT item->>'network_ref'
                        WHERE NOT EXISTS (SELECT FROM accounts.entry AS o WHERE o.link = e.link
                            AND o.network_ref = item->>'network_ref'
                            AND o.direction = e.direction))),
                    fee = coalesce(e.fee, (item->>'fee')::bigint),
                    tax = coalesce(e.tax, (item->>'tax')::bigint),
                    counterparty_ref = coalesce(e.counterparty_ref, item->>'counterparty_ref'),
                    booked_at = coalesce(e.booked_at, moment),
                    sort_at = coalesce(e.booked_at, moment, e.created_at)
                WHERE e.id = old.id;
            END IF;
            IF item->>'payee' IS NOT NULL THEN
                INSERT INTO accounts.note (entry_id, party_id, payee_name, payee_from)
                VALUES (fresh, target.party_id, decode(item->>'payee', 'hex'),
                    item->>'source_ref')
                ON CONFLICT (entry_id, party_id) DO UPDATE
                    SET payee_name = excluded.payee_name, payee_from = excluded.payee_from;
                INSERT INTO accounts.term (party_id, hash, source, entry_id)
                SELECT target.party_id, decode(h.value, 'hex'), 'payee', fresh
                FROM jsonb_array_elements_text(coalesce(item->'terms'->target.party_id, '[]')) AS h
                ON CONFLICT DO NOTHING;
            END IF;
            IF old.id IS NULL OR old.state <> wanted THEN
                told := told || jsonb_build_object('link', target.id, 'entry', fresh,
                    'movement_id', item->>'movement_id', 'direction', item->>'direction',
                    'source_ref', item->>'source_ref',
                    'amount', (item->>'amount')::bigint, 'currency', target.currency,
                    'type', item->>'type', 'state', wanted);
            END IF;
        END LOOP;
    END LOOP;
    RETURN told;
END;
$$;

CREATE FUNCTION accounts.count_verification(p_limit integer) RETURNS boolean
LANGUAGE plpgsql SECURITY INVOKER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    total integer;
BEGIN
    DELETE FROM accounts.verify_count WHERE minute < clock_timestamp() - interval '2 minutes';
    INSERT INTO accounts.verify_count AS c (minute, count)
    VALUES (date_trunc('minute', clock_timestamp()), 1)
    ON CONFLICT (minute) DO UPDATE SET count = c.count + 1
    RETURNING c.count INTO total;
    RETURN total <= p_limit;
END;
$$;

GRANT EXECUTE ON FUNCTION accounts.take_key(text, text, uuid, text),
    accounts.make_link(jsonb), accounts.see_entries(text, text, jsonb),
    accounts.end_relation(text), accounts.set_status(text, text, text, text, text, bigint),
    accounts.count_verification(integer) TO accounts_write;
GRANT EXECUTE ON FUNCTION accounts.shown(accounts.link) TO accounts_write, accounts_read;

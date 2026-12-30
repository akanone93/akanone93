-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The life of an order (BUS-017, BUS-020 to BUS-029): the only ways in which one changes.

-- Sends a draft for approval with the requirement of this moment (BUS-010, BUS-017).
CREATE FUNCTION business.send_order(p_order uuid) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target business.orders;
    need jsonb;
    have record;
BEGIN
    PERFORM 1 FROM business.account a JOIN business.orders o ON o.account_id = a.id
    WHERE o.id = p_order FOR UPDATE OF a;
    SELECT o.* INTO target FROM business.orders o WHERE o.id = p_order FOR UPDATE;
    IF target.state IS DISTINCT FROM 'draft' THEN
        RETURN jsonb_build_object('outcome', 'NOT_OPEN');
    END IF;
    -- Nothing new begins for a company that is suspended or closing.
    IF NOT EXISTS (SELECT 1 FROM business.account a
        WHERE a.id = target.account_id AND a.state = 'active') THEN
        RETURN jsonb_build_object('outcome', 'FORBIDDEN');
    END IF;
    need := business.requirement(target.account_id, target.movement_type, target.wallet_id,
        target.amount_minor, target.currency, target.new_supplier, target.kind = 'file');
    SELECT e.* INTO have FROM business.eligible(target) AS e;
    IF have.total < (need ->> 'total')::int OR have.a < (need ->> 'groupA')::int
        OR have.b < (need ->> 'groupB')::int THEN
        RETURN jsonb_build_object('outcome', 'APPROVERS_MISSING', 'requirement', need,
            'have', jsonb_build_object('total', have.total, 'groupA', have.a,
            'groupB', have.b));
    END IF;
    UPDATE business.orders SET state = 'waiting', requirement = need
    WHERE id = p_order;
    UPDATE business.orders SET remind_at = transaction_timestamp() WHERE id = p_order;
    PERFORM business.note(target.account_id, target.creator_id, 'order.sent', p_order::text,
        target.content_hash);
    RETURN business.order_told('OK', p_order);
END $$;

-- A new order for a content, sent at once; the same content again gives the same order.
CREATE FUNCTION business.create_order(p jsonb) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company business.account;
    found_order business.orders;
    lifetime bigint;
    p_id uuid := (p ->> 'id')::uuid;
    p_account text := p ->> 'account';
    p_creator text := p ->> 'creator';
    p_content_id text := p ->> 'content_id';
    p_wallet text := p ->> 'wallet';
    p_amount bigint := (p ->> 'amount')::bigint;
    p_hash text := p ->> 'hash';
BEGIN
    SELECT a.* INTO company FROM business.account a WHERE a.id = p_account FOR UPDATE;
    IF company.state IS DISTINCT FROM 'active' OR NOT (EXISTS (SELECT 1 FROM business.member m
        WHERE m.account_id = p_account AND m.party_id = p_creator AND m.state = 'active')
        OR EXISTS (SELECT 1 FROM business.technical_user t
        WHERE t.account_id = p_account AND t.party_id = p_creator AND t.state = 'active'))
        OR NOT p_wallet = ANY (company.wallet_ids) THEN
        RETURN jsonb_build_object('outcome', 'FORBIDDEN');
    END IF;
    -- Who uploaded a file is who sends it: nobody counts as second person of the own lines.
    IF p ->> 'kind' = 'file' AND NOT EXISTS (SELECT 1 FROM business.file f
        WHERE f.id = p_content_id AND f.account_id = p_account AND f.creator_id = p_creator) THEN
        RETURN jsonb_build_object('outcome', 'FORBIDDEN');
    END IF;
    SELECT o.* INTO found_order FROM business.orders o WHERE o.content_id = p_content_id;
    IF found_order.id IS NOT NULL THEN
        IF (found_order.account_id, found_order.content_hash, found_order.amount_minor)
            IS DISTINCT FROM (p_account, p_hash, p_amount) THEN
            -- Other content: all votes go and it is a draft again (BUS-021).
            IF found_order.account_id <> p_account OR business.return_order(found_order.id,
                'order.content_changed') ->> 'outcome' <> 'OK' THEN
                RETURN jsonb_build_object('outcome', 'CONTENT_CHANGED');
            END IF;
            UPDATE business.orders SET content_hash = p_hash, amount_minor = p_amount,
                currency = p ->> 'currency', wallet_id = p_wallet,
                movement_type = p ->> 'type',
                new_supplier = (p ->> 'new_supplier')::boolean,
                supplier_id = (p ->> 'supplier')::uuid WHERE id = found_order.id;
            RETURN jsonb_build_object('outcome', 'RETURNED', 'order', found_order.id,
                'requirement', found_order.requirement);
        END IF;
        IF found_order.state <> 'draft' THEN
            RETURN business.order_told('SAME', found_order.id);
        END IF;
        -- The supplier may have been removed or changed since: the draft is judged anew.
        UPDATE business.orders SET movement_type = p ->> 'type',
            new_supplier = (p ->> 'new_supplier')::boolean,
            supplier_id = (p ->> 'supplier')::uuid WHERE id = found_order.id;
        RETURN business.send_order(found_order.id);
    END IF;
    lifetime := coalesce((SELECT v.value FROM business.option v WHERE v.account_id = p_account
        AND v.key = 'business.approvalLifetime'), (p ->> 'lifetime')::bigint);
    INSERT INTO business.orders (id, account_id, creator_id, kind, service, content_id,
        wallet_id, amount_minor, currency, movement_type, new_supplier, supplier_id,
        content_hash, requirement, state, urgent, execute_on, expires_at)
    VALUES (p_id, p_account, p_creator, p ->> 'kind', p ->> 'service', p_content_id, p_wallet,
        p_amount, p ->> 'currency', p ->> 'type', (p ->> 'new_supplier')::boolean,
        (p ->> 'supplier')::uuid, p_hash, '{}', 'draft', (p ->> 'urgent')::boolean,
        (p ->> 'execute_on')::date, least(transaction_timestamp()
        + make_interval(secs => lifetime), (p ->> 'deadline')::timestamptz));
    -- With too few approvers it stays a draft, which the caller takes back (BUS-017).
    RETURN business.send_order(p_id);
END $$;

-- The votes of an order no longer hold.
CREATE FUNCTION business.discard_votes(p_order uuid) RETURNS void
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE business.vote SET discarded = true WHERE order_id = p_order AND NOT discarded;
$$;

-- A change of content: all votes go, the version rises, the order is a draft (BUS-021).
CREATE FUNCTION business.return_order(p_order uuid, p_why text) RETURNS jsonb
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target business.orders;
    voters jsonb;
BEGIN
    SELECT o.* INTO target FROM business.orders o WHERE o.id = p_order FOR UPDATE;
    IF target.state NOT IN ('draft', 'waiting', 'approved') OR target.release_started THEN
        RETURN jsonb_build_object('outcome', 'NOT_OPEN');
    END IF;
    SELECT coalesce(jsonb_agg(v.party_id), '[]') INTO voters FROM business.vote v
    WHERE v.order_id = p_order AND NOT v.discarded;
    PERFORM business.discard_votes(p_order);
    UPDATE business.orders SET state = 'draft', content_version = content_version + 1
    WHERE id = p_order;
    PERFORM business.note(target.account_id, 'system', p_why, p_order::text,
        target.content_hash);
    -- The earlier approvers are told (BUS-021).
    IF jsonb_array_length(voters) > 0 THEN
        INSERT INTO business.order_notice (account_id, kind, order_ids, party_ids)
        VALUES (target.account_id, 'returned', ARRAY[p_order::text],
            ARRAY(SELECT jsonb_array_elements_text(voters)));
    END IF;
    RETURN jsonb_build_object('outcome', 'OK', 'voters', voters);
END $$;

CREATE FUNCTION business.change_order(p_content_id text, p_hash text, p_amount bigint)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target business.orders;
    done jsonb;
BEGIN
    PERFORM 1 FROM business.account a JOIN business.orders o ON o.account_id = a.id
    WHERE o.content_id = p_content_id FOR UPDATE OF a;
    SELECT o.* INTO target FROM business.orders o WHERE o.content_id = p_content_id;
    IF target.id IS NULL THEN
        RETURN jsonb_build_object('outcome', 'NOT_FOUND');
    END IF;
    IF target.content_hash = p_hash AND target.amount_minor = p_amount THEN
        RETURN jsonb_build_object('outcome', 'OK', 'voters', '[]'::jsonb);
    END IF;
    done := business.return_order(target.id, 'order.content_changed');
    IF done ->> 'outcome' = 'OK' THEN
        UPDATE business.orders SET content_hash = p_hash, amount_minor = p_amount
        WHERE id = target.id;
    END IF;
    RETURN done;
END $$;

-- One vote, counted here: one after another on an account (BUS-022).
CREATE FUNCTION business.cast_vote(p_account text, p_order uuid, p_party text,
    p_approve boolean, p_version int, p_hash text, p_approval text, p_note text,
    p_today date, p_ussd boolean DEFAULT false) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company business.account;
    target business.orders;
    mine record;
BEGIN
    IF p_approve IS NULL THEN
        RAISE EXCEPTION 'a decision' USING ERRCODE = 'WC003';
    END IF;
    SELECT a.* INTO company FROM business.account a WHERE a.id = p_account FOR UPDATE;
    SELECT o.* INTO target FROM business.orders o
    WHERE o.id = p_order AND o.account_id = p_account FOR UPDATE;
    IF target.id IS NULL THEN
        RETURN jsonb_build_object('outcome', 'NOT_FOUND');
    END IF;
    -- A plain text page cannot show a file or a salary run (BUS-122).
    IF p_ussd AND (target.kind <> 'payment' OR target.service <> 'payments') THEN
        RETURN jsonb_build_object('outcome', 'NOT_USSD');
    END IF;
    IF target.state <> 'waiting' OR target.expires_at <= transaction_timestamp() THEN
        RETURN jsonb_build_object('outcome', 'NOT_OPEN');
    END IF;
    IF company.state <> 'active' THEN
        RETURN jsonb_build_object('outcome', 'FORBIDDEN');
    END IF;
    IF target.content_version <> p_version OR target.content_hash <> p_hash THEN
        RETURN jsonb_build_object('outcome', 'CONTENT_CHANGED');
    END IF;
    IF p_party = target.creator_id AND NOT (company.mode = 'single_owner'
        AND p_party = ANY (company.owner_ids)) THEN
        RETURN jsonb_build_object('outcome', 'OWN');
    END IF;
    IF EXISTS (SELECT 1 FROM business.vote v WHERE v.order_id = p_order
        AND v.party_id = p_party AND NOT v.discarded) THEN
        RETURN jsonb_build_object('outcome', 'NOT_OPEN');
    END IF;
    SELECT s.* INTO mine FROM business.seat_of(target, p_party, p_today) AS s;
    IF mine.seat IS NULL THEN
        RETURN jsonb_build_object('outcome', 'FORBIDDEN');
    END IF;
    IF (target.requirement ->> 'fixedOrder')::boolean
        AND mine.grp IS DISTINCT FROM 'a'
        AND (business.tally(p_order)).a < (target.requirement ->> 'groupA')::int THEN
        RETURN jsonb_build_object('outcome', 'ORDER');
    END IF;
    INSERT INTO business.vote (order_id, content_version, party_id, seat, grp, decision,
        approval_id, content_hash, note_ref)
    VALUES (p_order, p_version, p_party, mine.seat, mine.grp,
        CASE WHEN p_approve THEN 'approved' ELSE 'declined' END,
        CASE WHEN p_approve THEN p_approval END, p_hash, p_note);
    IF NOT p_approve THEN
        UPDATE business.orders SET state = 'declined' WHERE id = p_order;
    ELSIF business.met(p_order, target.requirement) THEN
        UPDATE business.orders SET state = 'approved' WHERE id = p_order;
    END IF;
    PERFORM business.note(p_account, p_party, CASE WHEN p_approve THEN 'order.approved'
        ELSE 'order.declined' END, p_order::text, p_hash);
    RETURN business.order_told('OK', p_order);
END $$;

-- The creator or an administrator takes an order back before it is carried out.
CREATE FUNCTION business.withdraw_order(p_account text, p_order uuid, p_party text)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target business.orders;
BEGIN
    PERFORM 1 FROM business.account a WHERE a.id = p_account FOR UPDATE;
    SELECT o.* INTO target FROM business.orders o
    WHERE o.id = p_order AND o.account_id = p_account FOR UPDATE;
    IF target.id IS NULL THEN
        RETURN jsonb_build_object('outcome', 'NOT_FOUND');
    END IF;
    IF target.creator_id <> p_party AND NOT business.is_admin(p_account, p_party) THEN
        RETURN jsonb_build_object('outcome', 'FORBIDDEN');
    END IF;
    IF target.state NOT IN ('draft', 'waiting', 'approved') OR target.release_started THEN
        RETURN jsonb_build_object('outcome', 'NOT_OPEN');
    END IF;
    UPDATE business.orders SET state = 'withdrawn' WHERE id = p_order;
    PERFORM business.note(p_account, p_party, 'order.withdrawn', p_order::text,
        target.content_hash);
    RETURN business.order_told('OK', p_order);
END $$;

CREATE FUNCTION business.add_comment(p_account text, p_order uuid, p_party text, p_ref text,
    p_urgent boolean DEFAULT false)
RETURNS integer LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM business.account a WHERE a.id = p_account FOR UPDATE;
    IF NOT EXISTS (SELECT 1 FROM business.orders o WHERE o.id = p_order
        AND o.account_id = p_account) OR NOT EXISTS (SELECT 1 FROM business.member m
        WHERE m.account_id = p_account AND m.party_id = p_party AND m.state = 'active') THEN
        RETURN NULL;
    END IF;
    IF (SELECT count(*) FROM business.comment c WHERE c.order_id = p_order) >= 100 THEN
        RETURN -1;
    END IF;
    -- Only the creator marks an order urgent, and only while it can be decided (BUS-027).
    IF p_urgent THEN
        UPDATE business.orders SET urgent = true WHERE id = p_order AND creator_id = p_party
            AND state IN ('draft', 'waiting');
        IF NOT FOUND THEN
            RETURN -3;
        END IF;
    END IF;
    INSERT INTO business.comment (order_id, party_id, comment_ref)
    VALUES (p_order, p_party, p_ref);
    RETURN (SELECT count(*)::int FROM business.comment c WHERE c.order_id = p_order);
END $$;

-- Before the approvals leave: from here on the order cannot be taken back. The evidence of
-- all approvers goes unchanged (BUS-020); nothing where the order is not due.
CREATE FUNCTION business.start_release(p_order uuid, p_today date) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target business.orders;
    -- The day of the database: a caller can only make it earlier for an execution date.
    today date := (transaction_timestamp() AT TIME ZONE 'UTC')::date;
BEGIN
    PERFORM 1 FROM business.account a JOIN business.orders o ON o.account_id = a.id
    WHERE o.id = p_order FOR UPDATE OF a;
    SELECT o.* INTO target FROM business.orders o WHERE o.id = p_order FOR UPDATE;
    IF target.state IS DISTINCT FROM 'approved' OR (NOT target.release_started
        AND (coalesce(target.execute_on > least(p_today, today), false) OR NOT EXISTS (
            SELECT 1 FROM business.account a WHERE a.id = target.account_id
            AND a.state = 'active'))) THEN
        RETURN NULL;
    END IF;
    -- A supplier of a file may have changed since it was checked: nothing leaves (BUS-041).
    IF NOT target.release_started AND target.kind = 'file' AND EXISTS (
        SELECT 1 FROM business.file_line l WHERE l.file_id = target.content_id
        AND NOT l.left_out
        AND business.details_differ(target.account_id, l.target_id, l.target_hash)) THEN
        RETURN NULL;
    END IF;
    -- A substitute counts only within the dates, also when the order is carried out (BUS-014).
    IF NOT target.release_started THEN
        UPDATE business.vote v SET discarded = true
        WHERE v.order_id = p_order AND NOT v.discarded AND v.seat <> v.party_id
            AND NOT EXISTS (SELECT 1 FROM business.substitution s
                WHERE s.account_id = target.account_id AND s.from_party = v.seat
                AND s.to_party = v.party_id AND today BETWEEN s.from_date AND s.to_date
                AND NOT EXISTS (SELECT 1 FROM business.substitution_end e
                    WHERE e.substitution_id = s.id));
        IF FOUND AND NOT business.met(p_order, target.requirement) THEN
            UPDATE business.orders SET state = 'waiting', remind_at = transaction_timestamp()
            WHERE id = p_order;
            RETURN NULL;
        END IF;
    END IF;
    UPDATE business.orders SET release_started = true
    WHERE id = p_order AND NOT release_started;
    RETURN jsonb_build_object('approvals', (SELECT jsonb_agg(jsonb_build_object(
            'party', v.party_id, 'approval', v.approval_id, 'content', v.content_hash)
            ORDER BY v.party_id) FROM business.vote v
        WHERE v.order_id = p_order AND NOT v.discarded AND v.decision = 'approved'));
END $$;

-- The other part has answered: it carries the order out, or refuses it as a whole.
CREATE FUNCTION business.released(p_order uuid, p_accepted boolean) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF p_accepted IS NULL THEN
        RAISE EXCEPTION 'an answer' USING ERRCODE = 'WC003';
    END IF;
    UPDATE business.orders SET handed = true,
        state = CASE WHEN p_accepted THEN 'executing' ELSE 'declined' END,
        result = CASE WHEN p_accepted THEN NULL ELSE 'refused' END
    WHERE id = p_order AND state = 'approved' AND release_started;
    RETURN FOUND;
END $$;

CREATE FUNCTION business.handed(p_order uuid) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE business.orders SET handed = true
    WHERE id = p_order AND state IN ('declined', 'expired', 'withdrawn') AND NOT handed;
$$;

CREATE FUNCTION business.finish_order(p_content_id text, p_result text) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE business.orders SET state = 'done', result = p_result
    WHERE content_id = p_content_id AND state = 'executing';
    RETURN FOUND;
END $$;

-- Orders whose time has passed (BUS-024).
CREATE FUNCTION business.expire_orders(p_limit integer) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    ids uuid[];
BEGIN
    SELECT coalesce(array_agg(d.id), '{}') INTO ids FROM (SELECT o.id FROM business.orders o
        WHERE o.state = 'waiting' AND o.expires_at <= transaction_timestamp()
        ORDER BY o.expires_at LIMIT p_limit FOR UPDATE SKIP LOCKED) AS d;
    UPDATE business.orders SET state = 'expired' WHERE id = ANY (ids);
    RETURN (SELECT coalesce(jsonb_agg(jsonb_build_object('order', o.id,
        'account', o.account_id)), '[]') FROM business.orders o WHERE o.id = ANY (ids));
END $$;

-- Waiting orders whose approvers are due a reminder; the next one is set here (BUS-027).
CREATE FUNCTION business.remind_orders(p_after bigint, p_urgent bigint, p_limit integer)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    ids uuid[];
BEGIN
    SELECT coalesce(array_agg(d.id), '{}') INTO ids FROM (SELECT o.id FROM business.orders o
        WHERE o.state = 'waiting' AND o.expires_at > transaction_timestamp()
        AND o.remind_at + make_interval(secs => coalesce((SELECT v.value FROM business.option v
            WHERE v.account_id = o.account_id AND v.key = CASE WHEN o.urgent
            THEN 'business.urgentReminderAfter' ELSE 'business.reminderAfter' END),
            CASE WHEN o.urgent THEN p_urgent ELSE p_after END)) <= transaction_timestamp()
        ORDER BY o.remind_at LIMIT p_limit FOR UPDATE SKIP LOCKED) AS d;
    UPDATE business.orders SET remind_at = transaction_timestamp() WHERE id = ANY (ids);
    RETURN (SELECT coalesce(jsonb_agg(business.order_told('OK', i)), '[]')
        FROM unnest(ids) AS i);
END $$;

-- A user who leaves, is suspended or loses a right: the votes on orders that are not yet
-- being carried out no longer count, and each order is counted again (BUS-003, BUS-008).
CREATE FUNCTION business.member_lost() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    open_order record;
BEGIN
    -- Whoever is removed stands in for nobody, nobody for the person, and no change that
    -- waits for the person or names the person in a substitution stays (BUS-003, BUS-008).
    IF NEW.state = 'removed' AND OLD.state <> 'removed' THEN
        INSERT INTO business.substitution_end (substitution_id)
        SELECT s.id FROM business.substitution s WHERE s.account_id = NEW.account_id
            AND (s.from_party = NEW.party_id OR s.to_party = NEW.party_id)
        ON CONFLICT (substitution_id) DO NOTHING;
        UPDATE business.change c SET state = 'withdrawn'
        WHERE c.account_id = NEW.account_id AND c.state = 'waiting'
            AND ((c.kind = 'user_change' AND c.item = NEW.party_id)
                OR (c.kind = 'substitute'
                    AND NEW.party_id IN (c.payload ->> 'from', c.payload ->> 'to')));
    END IF;
    IF NEW.state = OLD.state AND NEW.rights = OLD.rights AND NEW.external = OLD.external
        AND NEW.approval_group IS NOT DISTINCT FROM OLD.approval_group THEN
        RETURN NEW;
    END IF;
    IF OLD.state <> 'active' THEN
        RETURN NEW;
    END IF;
    FOR open_order IN
        WITH gone AS (
            UPDATE business.vote v SET discarded = true FROM business.orders o
            WHERE o.id = v.order_id AND o.account_id = NEW.account_id AND NOT v.discarded
                AND (v.party_id = NEW.party_id OR v.seat = NEW.party_id)
                AND o.state IN ('waiting', 'approved') AND NOT o.release_started
            RETURNING v.order_id)
        SELECT DISTINCT g.order_id AS id FROM gone g
    LOOP
        UPDATE business.orders o SET state = 'waiting', remind_at = transaction_timestamp()
        WHERE o.id = open_order.id AND o.state = 'approved'
            AND NOT business.met(o.id, o.requirement);
    END LOOP;
    RETURN NEW;
END $$;
CREATE TRIGGER member_lost AFTER UPDATE ON business.member
    FOR EACH ROW EXECUTE FUNCTION business.member_lost();

GRANT EXECUTE ON FUNCTION
    business.create_order(jsonb),
    business.send_order(uuid),
    business.change_order(text, text, bigint),
    business.cast_vote(text, uuid, text, boolean, int, text, text, text, date, boolean),
    business.withdraw_order(text, uuid, text),
    business.add_comment(text, uuid, text, text, boolean),
    business.start_release(uuid, date),
    business.released(uuid, boolean),
    business.handed(uuid),
    business.finish_order(text, text),
    business.expire_orders(integer),
    business.remind_orders(bigint, bigint, integer)
    TO business_write;

-- What an operation must know about an order of this account before it asks for the right.
CREATE FUNCTION business.order_facts(p_account text, p_order uuid, p_party text, p_today date)
RETURNS jsonb LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('wallet', o.wallet_id, 'amount', o.amount_minor::text,
        'currency', o.currency, 'service', o.service, 'kind', o.kind, 'state', o.state,
        'creator', o.creator_id, 'content_id', o.content_id, 'type', o.movement_type, 'seat',
        (business.seat_of(o, p_party, p_today)).seat,
        'voted', EXISTS (SELECT 1 FROM business.vote v WHERE v.order_id = o.id
            AND v.party_id = p_party AND NOT v.discarded))
    FROM business.orders o WHERE o.id = p_order AND o.account_id = p_account;
$$;

-- What is needed to tell the owner of the content how an order ended.
CREATE FUNCTION business.order_end(p_order uuid) RETURNS jsonb
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('state', o.state, 'kind', o.kind, 'content_id', o.content_id,
        'account', o.account_id, 'organisation', a.party_id, 'handed', o.handed)
    FROM business.orders o JOIN business.account a ON a.id = o.account_id
    WHERE o.id = p_order;
$$;

GRANT EXECUTE ON FUNCTION business.order_facts(text, uuid, text, date),
    business.order_end(uuid) TO business_write;

-- Suppliers (BUS-060 to BUS-063).
CREATE TABLE business.supplier (
    id uuid PRIMARY KEY,
    account_id text NOT NULL REFERENCES business.account (id),
    external_ref text NOT NULL CHECK (external_ref ~ '^xac_[0-9a-hjkmnp-tv-z]{26}$'),
    -- The account number as it may be shown, and its keyed hash: never the number.
    masked text NOT NULL CHECK (length(masked) BETWEEN 1 AND 100),
    details_hash text NOT NULL CHECK (details_hash ~ '^[0-9a-f]{64}$'),
    name_check text NOT NULL
        CHECK (name_check IN ('match', 'close', 'no_match', 'not_available')),
    proposed_by text NOT NULL CHECK (proposed_by ~ '^pty_'),
    confirmed_by text CHECK (confirmed_by ~ '^pty_'),
    reason_ref text CHECK (reason_ref ~ '^nte_[0-9a-hjkmnp-tv-z]{26}$'),
    usable_from timestamptz,
    -- Since when the saved account is this one (BUS-062).
    details_since timestamptz NOT NULL
        DEFAULT date_trunc('milliseconds', transaction_timestamp()),
    state text NOT NULL CHECK (state IN ('proposed', 'waiting_period', 'active', 'removed')),
    cause_id uuid NOT NULL,
    CONSTRAINT supplier_confirmed CHECK (state NOT IN ('waiting_period', 'active')
        OR (confirmed_by IS NOT NULL AND usable_from IS NOT NULL)),
    CONSTRAINT supplier_no_match CHECK (state NOT IN ('waiting_period', 'active')
        OR name_check <> 'no_match' OR reason_ref IS NOT NULL)
);
CREATE UNIQUE INDEX supplier_details ON business.supplier (account_id, details_hash)
    WHERE state <> 'removed';
CREATE UNIQUE INDEX supplier_ref ON business.supplier (account_id, external_ref)
    WHERE state <> 'removed';
CREATE INDEX supplier_account ON business.supplier (account_id, id);
CREATE INDEX supplier_due ON business.supplier (usable_from) WHERE state = 'waiting_period';
SELECT kit.keep('business.supplier', 'state');

CREATE FUNCTION business.guard_supplier() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'proposed' THEN
            RAISE EXCEPTION 'supplier begins proposed' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.state = 'removed' OR NEW.account_id <> OLD.account_id OR (NEW.state <> OLD.state
        AND (OLD.state, NEW.state) NOT IN (('proposed', 'waiting_period'),
            ('waiting_period', 'active'), ('waiting_period', 'proposed'),
            ('active', 'proposed'), ('proposed', 'removed'), ('waiting_period', 'removed'),
            ('active', 'removed'))) THEN
        RAISE EXCEPTION 'supplier state' USING ERRCODE = 'WC003';
    END IF;
    -- Other bank details start again with the name check and a second person.
    IF (NEW.external_ref, NEW.details_hash) IS DISTINCT FROM
        (OLD.external_ref, OLD.details_hash) AND NEW.state <> 'proposed' THEN
        RAISE EXCEPTION 'changed details are confirmed again' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'proposed' AND NEW.state = 'waiting_period'
        AND NEW.confirmed_by = NEW.proposed_by AND NOT EXISTS (
            SELECT 1 FROM business.account a WHERE a.id = NEW.account_id
            AND a.mode = 'single_owner' AND NEW.confirmed_by = ANY (a.owner_ids)) THEN
        RAISE EXCEPTION 'a second person confirms' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'active' AND OLD.state <> 'active'
        AND NEW.usable_from > transaction_timestamp() THEN
        RAISE EXCEPTION 'supplier still waits' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER supplier_guard BEFORE INSERT OR UPDATE ON business.supplier
    FOR EACH ROW EXECUTE FUNCTION business.guard_supplier();

-- As the interface shows it; active once the waiting time has passed.
CREATE FUNCTION business.supplier_shown(s business.supplier) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('supplierId', (s).id,
        'externalRef', (s).external_ref, 'masked', (s).masked,
        'nameCheck', 'BUSINESS_NAME_CHECK_' || upper((s).name_check),
        'state', 'BUSINESS_SUPPLIER_STATE_' || upper(CASE WHEN (s).state = 'waiting_period'
            AND (s).usable_from <= transaction_timestamp() THEN 'active' ELSE (s).state END),
        'proposedBy', (s).proposed_by, 'confirmedBy', (s).confirmed_by,
        'usableFrom', business.utc((s).usable_from),
        'detailsSince', business.utc((s).details_since)));
$$;

-- Orders to a supplier that are not yet carried out become drafts (BUS-063).
CREATE FUNCTION business.return_supplier_orders(p_supplier uuid) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    open_order record;
BEGIN
    FOR open_order IN SELECT o.id FROM business.orders o WHERE o.supplier_id = p_supplier
        AND o.state IN ('waiting', 'approved') AND NOT o.release_started ORDER BY o.id
    LOOP
        PERFORM business.return_order(open_order.id, 'order.supplier_changed');
    END LOOP;
END $$;

-- Whether the person is a user of this company with this right on suppliers (§10.2).
CREATE FUNCTION business.holds_on_suppliers(p_account text, p_person text, p_action text)
RETURNS boolean LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT 1 FROM business.member m, jsonb_array_elements(m.rights) AS r
        WHERE m.account_id = p_account AND m.party_id = p_person AND m.state = 'active'
        AND NOT m.external AND r ->> 'service' = 'BUSINESS_RIGHT_SERVICE_SUPPLIERS'
        AND r -> 'actions' ? p_action);
$$;

-- Adds a supplier, or changes the bank details of the one with p_id.
CREATE FUNCTION business.put_supplier(p_new boolean, p_id uuid, p_account text,
    p_person text, p_external text, p_masked text, p_hash text, p_check text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company business.account;
    found_row business.supplier;
BEGIN
    SELECT a.* INTO company FROM business.account a WHERE a.id = p_account FOR UPDATE;
    IF company.state IS DISTINCT FROM 'active'
        OR NOT business.holds_on_suppliers(p_account, p_person, 'BUSINESS_ACTION_CREATE') THEN
        RETURN jsonb_build_object('outcome', 'FORBIDDEN');
    END IF;
    IF NOT p_new THEN
        SELECT s.* INTO found_row FROM business.supplier s
        WHERE s.id = p_id AND s.account_id = p_account AND s.state <> 'removed';
        IF found_row.id IS NULL THEN
            RETURN jsonb_build_object('outcome', 'NOT_FOUND');
        END IF;
    END IF;
    IF EXISTS (SELECT 1 FROM business.supplier s WHERE s.account_id = p_account
        AND s.state <> 'removed' AND s.id <> p_id
        AND (s.details_hash = p_hash OR s.external_ref = p_external)) THEN
        RETURN jsonb_build_object('outcome', 'EXISTS');
    END IF;
    IF p_new THEN
        INSERT INTO business.supplier (id, account_id, external_ref, masked, details_hash,
            name_check, proposed_by, state)
        VALUES (p_id, p_account, p_external, p_masked, p_hash, p_check, p_person, 'proposed');
    ELSE
        UPDATE business.supplier SET external_ref = p_external, masked = p_masked,
            details_hash = p_hash, name_check = p_check, proposed_by = p_person,
            details_since = CASE WHEN details_hash = p_hash THEN details_since
                ELSE date_trunc('milliseconds', transaction_timestamp()) END,
            confirmed_by = NULL, reason_ref = NULL, usable_from = NULL, state = 'proposed'
        WHERE id = p_id;
        PERFORM business.return_supplier_orders(p_id);
    END IF;
    PERFORM business.note(p_account, p_person, CASE WHEN p_new THEN 'supplier.added'
        ELSE 'supplier.changed' END, p_id::text, NULL);
    RETURN jsonb_build_object('outcome', 'OK', 'supplier', (SELECT business.supplier_shown(s)
        FROM business.supplier s WHERE s.id = p_id));
END $$;

CREATE FUNCTION business.confirm_supplier(p_account text, p_id uuid, p_person text,
    p_reason text, p_wait bigint) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company business.account;
    found_row business.supplier;
    wait bigint;
BEGIN
    SELECT a.* INTO company FROM business.account a WHERE a.id = p_account FOR UPDATE;
    SELECT s.* INTO found_row FROM business.supplier s
    WHERE s.id = p_id AND s.account_id = p_account;
    IF found_row.id IS NULL OR found_row.state = 'removed' THEN
        RETURN jsonb_build_object('outcome', 'NOT_FOUND');
    END IF;
    IF company.state <> 'active'
        OR NOT business.holds_on_suppliers(p_account, p_person, 'BUSINESS_ACTION_APPROVE') THEN
        RETURN jsonb_build_object('outcome', 'FORBIDDEN');
    END IF;
    IF found_row.state <> 'proposed' THEN
        RETURN jsonb_build_object('outcome', 'STATE');
    END IF;
    IF p_person = found_row.proposed_by AND NOT (company.mode = 'single_owner'
        AND p_person = ANY (company.owner_ids)) THEN
        RETURN jsonb_build_object('outcome', 'SAME_PERSON');
    END IF;
    IF found_row.name_check = 'no_match' AND p_reason IS NULL THEN
        RETURN jsonb_build_object('outcome', 'REASON');
    END IF;
    wait := coalesce((SELECT v.value FROM business.option v WHERE v.account_id = p_account
        AND v.key = 'business.supplierWait'), p_wait);
    UPDATE business.supplier SET state = 'waiting_period', confirmed_by = p_person,
        reason_ref = p_reason, usable_from = date_trunc('milliseconds',
        transaction_timestamp()) + make_interval(secs => wait) WHERE id = p_id;
    PERFORM business.note(p_account, p_person, 'supplier.confirmed', p_id::text, NULL);
    RETURN jsonb_build_object('outcome', 'OK', 'supplier', (SELECT business.supplier_shown(s)
        FROM business.supplier s WHERE s.id = p_id));
END $$;

CREATE FUNCTION business.remove_supplier(p_account text, p_id uuid, p_person text)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM business.account a WHERE a.id = p_account AND a.state = 'active'
    FOR UPDATE;
    IF NOT FOUND THEN
        RETURN 'FORBIDDEN';
    END IF;
    UPDATE business.supplier SET state = 'removed'
    WHERE id = p_id AND account_id = p_account AND state <> 'removed';
    IF NOT FOUND THEN
        RETURN 'NOT_FOUND';
    END IF;
    PERFORM business.return_supplier_orders(p_id);
    PERFORM business.note(p_account, p_person, 'supplier.removed', p_id::text, NULL);
    RETURN 'OK';
END $$;

-- The supplier of this receiver, or of this ID, and whether it can be paid now.
CREATE FUNCTION business.supplier_of(p_account text, p_id uuid, p_target text)
RETURNS jsonb LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT business.supplier_shown(s) FROM business.supplier s
    WHERE s.account_id = p_account AND s.state <> 'removed'
        AND CASE WHEN p_id IS NULL THEN s.external_ref = p_target ELSE s.id = p_id END;
$$;

CREATE FUNCTION business.activate_suppliers(p_limit integer) RETURNS integer
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    done integer;
BEGIN
    UPDATE business.supplier SET state = 'active' WHERE id IN (
        SELECT s.id FROM business.supplier s WHERE s.state = 'waiting_period'
        AND s.usable_from <= transaction_timestamp()
        ORDER BY s.usable_from LIMIT p_limit FOR UPDATE SKIP LOCKED);
    GET DIAGNOSTICS done = ROW_COUNT;
    RETURN done;
END $$;

REVOKE INSERT, UPDATE, DELETE ON business.supplier FROM business_write;

-- An order as the interface shows it, with the votes that hold and the comments.
CREATE FUNCTION business.order_shown(o business.orders) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('orderId', (o).id,
        'accountId', (o).account_id, 'creatorId', (o).creator_id,
        'kind', 'BUSINESS_ORDER_KIND_' || upper((o).kind),
        CASE (o).kind WHEN 'payment' THEN 'movementId' WHEN 'file' THEN 'fileId'
            ELSE 'mandateId' END, (o).content_id,
        'contentHash', (o).content_hash, 'contentVersion', (o).content_version,
        'requirement', (o).requirement,
        'state', 'BUSINESS_ORDER_STATE_' || upper((o).state),
        'result', 'BUSINESS_ORDER_RESULT_' || upper((o).result), 'urgent', (o).urgent,
        'expiresAt', business.utc((o).expires_at),
        'amount', jsonb_build_object('currencyCode', (o).currency,
            'minorUnits', (o).amount_minor::text)))
    || jsonb_build_object(
        'votes', (SELECT coalesce(jsonb_agg(jsonb_strip_nulls(jsonb_build_object(
                'partyId', v.party_id, 'group', 'BUSINESS_GROUP_' || upper(v.grp),
                'decision', CASE v.decision WHEN 'approved' THEN 'BUSINESS_DECISION_APPROVE'
                    ELSE 'BUSINESS_DECISION_DECLINE' END,
                'approvalId', v.approval_id, 'contentHash', v.content_hash,
                'onBehalfOf', nullif(v.seat, v.party_id), 'commentRef', v.note_ref))
                ORDER BY v.party_id), '[]')
            FROM business.vote v WHERE v.order_id = (o).id AND NOT v.discarded),
        'comments', (SELECT coalesce(jsonb_agg(jsonb_build_object('partyId', c.party_id,
                'commentRef', c.comment_ref, 'at', business.utc(c.at))
                ORDER BY c.at, c.id), '[]')
            FROM business.comment c WHERE c.order_id = (o).id));
$$;

CREATE FUNCTION business.order_row(o business.orders) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('orderId', (o).id,
        'kind', 'BUSINESS_ORDER_KIND_' || upper((o).kind),
        'state', 'BUSINESS_ORDER_STATE_' || upper((o).state),
        'result', 'BUSINESS_ORDER_RESULT_' || upper((o).result), 'urgent', (o).urgent,
        'expiresAt', business.utc((o).expires_at),
        'amount', jsonb_build_object('currencyCode', (o).currency,
            'minorUnits', (o).amount_minor::text), 'creatorId', (o).creator_id));
$$;

-- One order, of this account where one is given.
CREATE FUNCTION business.get_order(p_account text, p_order uuid) RETURNS jsonb
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('order', business.order_shown(o), 'wallet', o.wallet_id,
        'service', o.service)
    FROM business.orders o WHERE o.id = p_order
        AND (p_account IS NULL OR o.account_id = p_account);
$$;

-- The orders of the accounts that the caller may see, by service; 50 a page.
CREATE FUNCTION business.list_orders(p_account text, p_state text, p_after uuid,
    p_payments text[], p_files text[], p_salary text[]) RETURNS jsonb
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH page AS (
        SELECT o.* FROM business.orders o
        WHERE o.account_id = p_account AND (p_state IS NULL OR o.state = p_state)
            AND (p_after IS NULL OR o.id > p_after)
            AND CASE o.service WHEN 'payments' THEN o.wallet_id = ANY (p_payments)
                WHEN 'files' THEN o.wallet_id = ANY (p_files)
                ELSE o.wallet_id = ANY (p_salary) END
        ORDER BY o.id LIMIT 50
    )
    SELECT jsonb_strip_nulls(jsonb_build_object('orders',
        (SELECT coalesce(jsonb_agg(business.order_row(p::business.orders) ORDER BY p.id), '[]')
            FROM page p),
        'nextPageToken', CASE WHEN (SELECT count(*) FROM page) = 50
            THEN (SELECT p.id FROM page p ORDER BY p.id DESC LIMIT 1) END,
        'asOf', business.utc(transaction_timestamp())));
$$;

-- What waits for this person: urgent first, then by expiry; only what the person can
-- decide (BUS-026).
CREATE FUNCTION business.list_waiting(p_account text, p_party text, p_today date,
    p_after uuid, p_ussd boolean DEFAULT false) RETURNS jsonb
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH page AS (
        SELECT o.* FROM business.orders o
        WHERE o.account_id = p_account AND o.state = 'waiting'
            AND (NOT p_ussd OR (o.kind = 'payment' AND o.service = 'payments'))
            AND o.expires_at > transaction_timestamp()
            AND (p_after IS NULL OR (NOT o.urgent, o.expires_at, o.id) > (SELECT
                NOT a.urgent, a.expires_at, a.id FROM business.orders a
                WHERE a.id = p_after AND a.account_id = p_account))
            AND (business.seat_of(o, p_party, p_today)).seat IS NOT NULL
            AND NOT EXISTS (SELECT 1 FROM business.vote v WHERE v.order_id = o.id
                AND v.party_id = p_party AND NOT v.discarded)
        ORDER BY NOT o.urgent, o.expires_at, o.id LIMIT 50
    )
    SELECT jsonb_strip_nulls(jsonb_build_object('orders',
        (SELECT coalesce(jsonb_agg(business.order_row(p::business.orders)
            ORDER BY NOT p.urgent, p.expires_at, p.id), '[]') FROM page p),
        'nextPageToken', CASE WHEN (SELECT count(*) FROM page) = 50 THEN (SELECT p.id
            FROM page p ORDER BY NOT p.urgent DESC, p.expires_at DESC, p.id DESC LIMIT 1) END,
        'asOf', business.utc(transaction_timestamp())));
$$;

CREATE FUNCTION business.list_suppliers(p_account text, p_after uuid) RETURNS jsonb
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH page AS (
        SELECT s.* FROM business.supplier s WHERE s.account_id = p_account
            AND (p_after IS NULL OR s.id > p_after) ORDER BY s.id LIMIT 50
    )
    SELECT jsonb_strip_nulls(jsonb_build_object('suppliers',
        (SELECT coalesce(jsonb_agg(business.supplier_shown(p::business.supplier)
            ORDER BY p.id), '[]') FROM page p),
        'nextPageToken', CASE WHEN (SELECT count(*) FROM page) = 50
            THEN (SELECT p.id FROM page p ORDER BY p.id DESC LIMIT 1) END,
        'asOf', business.utc(transaction_timestamp())));
$$;

GRANT EXECUTE ON FUNCTION
    business.put_supplier(boolean, uuid, text, text, text, text, text, text),
    business.confirm_supplier(text, uuid, text, text, bigint),
    business.remove_supplier(text, uuid, text),
    business.supplier_of(text, uuid, text),
    business.activate_suppliers(integer),
    business.get_order(text, uuid),
    business.list_orders(text, text, uuid, text[], text[], text[]),
    business.list_waiting(text, text, date, uuid, boolean),
    business.list_suppliers(text, uuid)
    TO business_write;

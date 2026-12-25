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
    IF company.state IS DISTINCT FROM 'active' OR NOT EXISTS (SELECT 1 FROM business.member m
        WHERE m.account_id = p_account AND m.party_id = p_creator AND m.state = 'active')
        OR NOT p_wallet = ANY (company.wallet_ids) THEN
        RETURN jsonb_build_object('outcome', 'FORBIDDEN');
    END IF;
    SELECT o.* INTO found_order FROM business.orders o WHERE o.content_id = p_content_id;
    IF found_order.id IS NOT NULL THEN
        IF (found_order.account_id, found_order.content_hash, found_order.amount_minor)
            IS DISTINCT FROM (p_account, p_hash, p_amount) THEN
            RETURN jsonb_build_object('outcome', 'CONTENT_CHANGED');
        END IF;
        IF found_order.state <> 'draft' THEN
            RETURN business.order_told('SAME', found_order.id);
        END IF;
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
    p_today date) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company business.account;
    target business.orders;
    mine record;
BEGIN
    SELECT a.* INTO company FROM business.account a WHERE a.id = p_account FOR UPDATE;
    SELECT o.* INTO target FROM business.orders o
    WHERE o.id = p_order AND o.account_id = p_account FOR UPDATE;
    IF target.id IS NULL THEN
        RETURN jsonb_build_object('outcome', 'NOT_FOUND');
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

CREATE FUNCTION business.add_comment(p_account text, p_order uuid, p_party text, p_ref text)
RETURNS integer LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM business.account a WHERE a.id = p_account FOR UPDATE;
    IF NOT EXISTS (SELECT 1 FROM business.orders o WHERE o.id = p_order
        AND o.account_id = p_account) THEN
        RETURN NULL;
    END IF;
    IF (SELECT count(*) FROM business.comment c WHERE c.order_id = p_order) >= 100 THEN
        RETURN -1;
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
BEGIN
    PERFORM 1 FROM business.account a JOIN business.orders o ON o.account_id = a.id
    WHERE o.id = p_order FOR UPDATE OF a;
    SELECT o.* INTO target FROM business.orders o WHERE o.id = p_order FOR UPDATE;
    IF target.state IS DISTINCT FROM 'approved' OR (NOT target.release_started
        AND (coalesce(target.execute_on > p_today, false) OR NOT EXISTS (
            SELECT 1 FROM business.account a WHERE a.id = target.account_id
            AND a.state = 'active'))) THEN
        RETURN NULL;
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
    business.cast_vote(text, uuid, text, boolean, int, text, text, text, date),
    business.withdraw_order(text, uuid, text),
    business.add_comment(text, uuid, text, text),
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

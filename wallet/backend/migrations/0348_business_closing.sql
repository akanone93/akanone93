-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Announcements of changes, the yearly review, the record of actions, closing and change of
-- owner (BUS-015, BUS-113 to BUS-116, BUS-120, BUS-121).

-- A change that was withdrawn is told once; with it, the list says whom.
CREATE FUNCTION business.take_ended() RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH due AS (SELECT c.id FROM business.change c
        WHERE c.state = 'withdrawn' AND NOT c.told_ended ORDER BY c.id LIMIT 500
        FOR UPDATE SKIP LOCKED),
    done AS (UPDATE business.change c SET told_ended = true FROM due WHERE c.id = due.id
        RETURNING c.account_id, c.id, c.kind)
    SELECT coalesce(jsonb_agg(jsonb_build_object('account', d.account_id, 'change', d.id,
        'kind', d.kind)), '[]')::text FROM done d;
$$;

-- A change that the guard did not take is told the first time only.
CREATE FUNCTION business.untaken(p_change uuid) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH done AS (UPDATE business.change c SET told_untaken = true
        WHERE c.id = p_change AND c.state = 'waiting' AND NOT c.told_untaken
        RETURNING c.account_id, c.id, c.kind)
    SELECT coalesce(jsonb_agg(jsonb_build_object('account', d.account_id, 'change', d.id,
        'kind', d.kind)), '[]')::text FROM done d;
$$;

-- The yearly review (BUS-113).
ALTER TABLE business.member ADD COLUMN reviewed_at timestamptz NOT NULL
    DEFAULT transaction_timestamp();
ALTER TABLE business.member ADD COLUMN review_asked_at timestamptz;
CREATE INDEX member_review_due ON business.member (reviewed_at)
    WHERE state = 'active' AND review_asked_at IS NULL;
CREATE INDEX member_review_late ON business.member (review_asked_at)
    WHERE state = 'active' AND review_asked_at IS NOT NULL;

-- A user who becomes active again begins a new period.
CREATE FUNCTION business.review_restart() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state = 'active' AND OLD.state <> 'active' THEN
        NEW.reviewed_at := transaction_timestamp();
        NEW.review_asked_at := NULL;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER member_review BEFORE UPDATE ON business.member
    FOR EACH ROW EXECUTE FUNCTION business.review_restart();

-- Suspends who was not confirmed in time, never the last administrator, then asks for those
-- whose period has ended. One statement each, however many users.
CREATE FUNCTION business.review_run(p_period bigint, p_grace bigint) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    locked text[];
    suspended jsonb;
    asked jsonb;
BEGIN
    SELECT coalesce(array_agg(l.id), '{}') INTO locked FROM (SELECT a.id FROM business.account a
        WHERE a.state = 'active' AND a.id IN (SELECT m.account_id FROM business.member m
            WHERE m.state = 'active' AND (
                (m.review_asked_at IS NULL AND m.reviewed_at
                    <= transaction_timestamp() - make_interval(secs => p_period))
                OR m.review_asked_at <= transaction_timestamp() - make_interval(secs => p_grace))
            ORDER BY m.account_id LIMIT 500)
        ORDER BY a.id FOR UPDATE) AS l;
    WITH late AS (SELECT m.account_id, m.party_id, m.administer, m.reviewed_at
        FROM business.member m WHERE m.account_id = ANY (locked) AND m.state = 'active'
        AND m.review_asked_at <= transaction_timestamp() - make_interval(secs => p_grace)),
    stays AS (SELECT DISTINCT ON (l.account_id) l.account_id, l.party_id FROM late l
        WHERE l.administer AND NOT EXISTS (SELECT 1 FROM business.member o
            WHERE o.account_id = l.account_id AND o.state = 'active' AND o.administer
            AND NOT EXISTS (SELECT 1 FROM late x WHERE x.account_id = o.account_id
                AND x.party_id = o.party_id))
        ORDER BY l.account_id, l.reviewed_at DESC, l.party_id),
    done AS (UPDATE business.member m SET state = 'suspended', changed_by = 'system'
        FROM late l WHERE m.account_id = l.account_id AND m.party_id = l.party_id
        AND NOT EXISTS (SELECT 1 FROM stays s WHERE s.account_id = l.account_id
            AND s.party_id = l.party_id)
        RETURNING m.account_id, m.party_id)
    SELECT coalesce(jsonb_agg(jsonb_build_object('account', d.account_id,
        'party', d.party_id)), '[]') INTO suspended FROM done d;
    UPDATE business.change c SET state = 'withdrawn'
    FROM jsonb_to_recordset(suspended) AS s (account text, party text)
    WHERE c.account_id = s.account AND c.proposer = s.party AND c.state = 'waiting';
    INSERT INTO business.task (kind, account_id, party_id)
    SELECT 'end_sessions', s.account, s.party
    FROM jsonb_to_recordset(suspended) AS s (account text, party text);
    INSERT INTO business.audit (account_id, actor, action, subject)
    SELECT s.account, 'system', 'user.review_missed', s.party
    FROM jsonb_to_recordset(suspended) AS s (account text, party text);
    WITH done AS (UPDATE business.member m SET review_asked_at = transaction_timestamp()
        WHERE m.account_id = ANY (locked) AND m.state = 'active' AND m.review_asked_at IS NULL
        AND m.reviewed_at <= transaction_timestamp() - make_interval(secs => p_period)
        RETURNING m.account_id, m.party_id),
    grouped AS (SELECT d.account_id, jsonb_agg(d.party_id ORDER BY d.party_id) AS parties
        FROM done d GROUP BY d.account_id)
    SELECT coalesce(jsonb_agg(jsonb_build_object('account', g.account_id,
        'parties', g.parties)), '[]') INTO asked FROM grouped g;
    RETURN jsonb_build_object('asked', asked, 'suspended', suspended)::text;
END $$;

-- BUS-115: nobody confirms the own access while another administrator is active.
CREATE FUNCTION business.confirm_users(p_account text, p_actor text, p_parties text[])
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM business.account WHERE id = p_account FOR UPDATE;
    IF NOT business.is_admin(p_account, p_actor) THEN
        RETURN 'FORBIDDEN';
    END IF;
    IF (SELECT count(*) FROM business.member m WHERE m.account_id = p_account
        AND m.state = 'active' AND m.party_id = ANY (p_parties)) <> cardinality(p_parties) THEN
        RETURN 'NOT_FOUND';
    END IF;
    IF p_actor = ANY (p_parties) AND NOT business.is_last_admin(p_account, p_actor) THEN
        RETURN 'OWN';
    END IF;
    UPDATE business.member SET reviewed_at = transaction_timestamp(), review_asked_at = NULL
    WHERE account_id = p_account AND party_id = ANY (p_parties);
    INSERT INTO business.audit (account_id, actor, action, subject)
    SELECT p_account, p_actor, 'user.confirmed', p FROM unnest(p_parties) AS p;
    RETURN 'OK';
END $$;

-- BUS-114: every change that a person makes for a company is recorded with its content.
CREATE FUNCTION business.record_action(p_org text, p_person text, p_operation text,
    p_content text) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO business.audit (account_id, actor, action, subject, content_hash)
    SELECT a.id, p_person, 'op.' || lower(regexp_replace(p_operation, '([a-z])([A-Z])',
        '\1_\2', 'g')), a.id, encode(sha256(convert_to(p_content, 'UTF8')), 'hex')
    FROM business.account a WHERE a.party_id = p_org ORDER BY (a.state = 'closed'), a.id DESC
    LIMIT 1;
$$;

-- What needs attention, for an administrator only; most important first, without a score.
CREATE FUNCTION business.attention(p_account text, p_person text) RETURNS text
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(jsonb_agg(jsonb_build_object('code', x.code,
        'values', jsonb_build_array(x.n::text), 'action', x.action) ORDER BY x.rank), '[]')::text
    FROM (SELECT 1 AS rank, 'review.due' AS code, count(*) AS n,
            'business.ConfirmUsers' AS action
        FROM business.member m WHERE m.account_id = p_account AND m.state = 'active'
            AND m.review_asked_at IS NOT NULL
        UNION ALL
        SELECT 2, 'statement.not_delivered', count(*), 'business.ListDeliveries'
        FROM business.delivery_run r WHERE r.account_id = p_account AND r.done_at IS NULL
            AND r.failing_since IS NOT NULL) AS x
    WHERE x.n > 0 AND business.is_admin(p_account, p_person);
$$;

-- Closing (BUS-120). A new obligation begins only while the company is not closing; the lock
-- of the account makes it wait for a closing that runs, and the other way round.
CREATE FUNCTION business.not_closing() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    now_state text;
BEGIN
    SELECT a.state INTO now_state FROM business.account a
    WHERE a.id = NEW.account_id FOR SHARE;
    IF now_state IN ('closing', 'closed') THEN
        RAISE EXCEPTION 'company is closing' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER orders_open BEFORE INSERT ON business.orders
    FOR EACH ROW EXECUTE FUNCTION business.not_closing();
CREATE TRIGGER file_open BEFORE INSERT ON business.file
    FOR EACH ROW EXECUTE FUNCTION business.not_closing();
CREATE TRIGGER invoice_open BEFORE INSERT ON business.invoice
    FOR EACH ROW EXECUTE FUNCTION business.not_closing();
CREATE TRIGGER collection_open BEFORE INSERT ON business.collection
    FOR EACH ROW EXECUTE FUNCTION business.not_closing();

-- What this module holds open. Each part has its index on the account.
CREATE FUNCTION business.open_items(p_account text) RETURNS jsonb
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(jsonb_agg(x.action), '[]') FROM (
        SELECT 'business.WithdrawOrder' AS action WHERE EXISTS (SELECT 1 FROM business.orders o
            WHERE o.account_id = p_account AND o.state IN ('waiting', 'approved', 'executing'))
        UNION ALL
        SELECT 'business.StopFile' WHERE EXISTS (SELECT 1 FROM business.file f
            WHERE f.account_id = p_account
            AND (f.state IN ('submitted', 'approved', 'scheduled', 'executing')
                -- The lines of a stopped file that have left still end one way or the other.
                OR (f.state = 'stopped' AND EXISTS (SELECT 1 FROM business.file_line l
                    WHERE l.file_id = f.id AND l.state IN ('sending', 'pending')))))
        UNION ALL
        SELECT 'business.CancelInvoice' WHERE EXISTS (SELECT 1 FROM business.invoice i
            WHERE i.account_id = p_account
            AND i.state IN ('sent', 'seen', 'partly_paid', 'overdue'))
        UNION ALL
        SELECT 'business.CloseCollection' WHERE EXISTS (SELECT 1 FROM business.collection c
            WHERE c.account_id = p_account AND c.state = 'open')) AS x;
$$;

-- An owner asks for the end. Only a company with nothing open begins to close.
CREATE FUNCTION business.start_closure(p_account text, p_person text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company business.account;
BEGIN
    SELECT a.* INTO company FROM business.account a WHERE a.id = p_account FOR UPDATE;
    IF company.id IS NULL OR NOT coalesce(p_person = ANY (company.owner_ids), false)
        OR NOT EXISTS (SELECT 1 FROM business.member m WHERE m.account_id = p_account
            AND m.party_id = p_person AND m.state = 'active') THEN
        RETURN 'FORBIDDEN';
    END IF;
    IF business.open_items(p_account) <> '[]'::jsonb THEN
        RETURN 'OPEN';
    END IF;
    IF company.state = 'closing' THEN
        RETURN 'OK';
    ELSIF company.state NOT IN ('active', 'suspended') THEN
        RETURN 'STATE';
    END IF;
    UPDATE business.account SET state = 'closing', suspended_by = NULL, changed_by = p_person,
        changed_second = NULL, etag = etag + 1 WHERE id = p_account;
    PERFORM business.note(p_account, p_person, 'account.closing', p_account, NULL);
    RETURN 'OK';
END $$;

-- The company of an organisation that is not closed, with what is open here.
CREATE FUNCTION business.closure_facts(p_org text) RETURNS text
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('account', a.id, 'wallets', to_jsonb(a.wallet_ids),
        'items', business.open_items(a.id))::text
    FROM business.account a WHERE a.party_id = p_org AND a.state <> 'closed';
$$;

-- The end: drafts go, users and waiting changes end; every record stays.
CREATE FUNCTION business.close_account(p_account text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company business.account;
BEGIN
    SELECT a.* INTO company FROM business.account a WHERE a.id = p_account FOR UPDATE;
    IF company.state = 'closed' THEN
        RETURN 'ALREADY';
    ELSIF company.state IS DISTINCT FROM 'closing' THEN
        RETURN 'STATE';
    ELSIF business.open_items(p_account) <> '[]'::jsonb THEN
        RETURN 'OPEN';
    END IF;
    PERFORM business.return_order(o.id, 'account.closing') FROM business.orders o
    WHERE o.account_id = p_account AND o.state = 'waiting';
    UPDATE business.change SET state = 'withdrawn'
    WHERE account_id = p_account AND state = 'waiting';
    INSERT INTO business.task (kind, account_id, party_id)
    SELECT 'end_sessions', m.account_id, m.party_id FROM business.member m
    WHERE m.account_id = p_account AND m.state IN ('active', 'suspended');
    INSERT INTO business.task (kind, account_id, party_id, relation_id)
    SELECT 'end_relation', m.account_id, m.party_id, m.relation_id FROM business.member m
    WHERE m.account_id = p_account AND m.state IN ('invited', 'active', 'suspended')
        AND m.relation_id IS NOT NULL;
    UPDATE business.member SET state = 'removed', changed_by = 'system'
    WHERE account_id = p_account AND state IN ('invited', 'active', 'suspended');
    UPDATE business.account SET state = 'closed', changed_by = 'system', changed_second = NULL,
        etag = etag + 1 WHERE id = p_account;
    PERFORM business.note(p_account, 'system', 'account.closed', p_account, NULL);
    RETURN 'OK';
END $$;

-- BUS-121: the owners that onboarding has confirmed. The former lose every right, and what
-- they created or approved and is not yet carried out goes back to draft.
CREATE FUNCTION business.change_owners(p_account text, p_owners text[], p_rights jsonb)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company business.account;
    former text[];
BEGIN
    SELECT a.* INTO company FROM business.account a WHERE a.id = p_account FOR UPDATE;
    IF company.id IS NULL OR company.state = 'closed' OR cardinality(p_owners) < 1 THEN
        RETURN 'STATE';
    END IF;
    SELECT coalesce(array_agg(o), '{}') INTO former FROM unnest(company.owner_ids) AS o
    WHERE NOT o = ANY (p_owners);
    PERFORM business.return_order(o.id, 'owner.changed') FROM business.orders o
    WHERE o.account_id = p_account AND o.state IN ('waiting', 'approved')
        AND NOT o.release_started AND (o.creator_id = ANY (former) OR EXISTS (
            SELECT 1 FROM business.vote v WHERE v.order_id = o.id AND NOT v.discarded
            AND (v.party_id = ANY (former) OR v.seat = ANY (former))));
    UPDATE business.change SET state = 'withdrawn'
    WHERE account_id = p_account AND proposer = ANY (former) AND state = 'waiting';
    INSERT INTO business.task (kind, account_id, party_id)
    SELECT 'end_sessions', p_account, f FROM unnest(former) AS f;
    INSERT INTO business.task (kind, account_id, party_id, relation_id)
    SELECT 'end_relation', m.account_id, m.party_id, m.relation_id FROM business.member m
    WHERE m.account_id = p_account AND m.party_id = ANY (former) AND m.relation_id IS NOT NULL
        AND m.state IN ('invited', 'active', 'suspended');
    UPDATE business.member SET state = 'removed', administer = false, rights = '[]',
        changed_by = 'system' WHERE account_id = p_account AND party_id = ANY (former);
    -- The new list comes first: only an owner begins active.
    UPDATE business.account SET owner_ids = p_owners, changed_by = 'system',
        changed_second = NULL, etag = etag + 1
    WHERE id = p_account AND owner_ids <> p_owners;
    -- A person who had left comes back as an invited user first; the guard asks for it.
    UPDATE business.member SET state = 'invited', changed_by = 'system',
        invited_until = transaction_timestamp() + interval '1 day'
    WHERE account_id = p_account AND party_id = ANY (p_owners) AND state IN ('removed',
        'expired');
    -- A new owner who was a user keeps the relation and gets the rights of an owner.
    INSERT INTO business.member (account_id, party_id, state, approval_group, rights,
        administer, external, changed_by)
    SELECT p_account, o, 'active', 'a', p_rights, true, false, 'system'
    FROM unnest(p_owners) AS o WHERE NOT o = ANY (company.owner_ids)
    ON CONFLICT (account_id, party_id) DO UPDATE SET state = 'active', relation_id =
        CASE WHEN business.member.state = 'active' THEN business.member.relation_id END,
        approval_group = 'a', rights = excluded.rights, administer = true, external = false,
        changed_by = 'system';
    INSERT INTO business.audit (account_id, actor, action, subject)
    SELECT p_account, 'system', 'owner.removed', f FROM unnest(former) AS f;
    PERFORM business.recount(p_account, 'system');
    RETURN 'OK';
END $$;

GRANT EXECUTE ON FUNCTION
    business.take_ended(),
    business.untaken(uuid),
    business.review_run(bigint, bigint),
    business.confirm_users(text, text, text[]),
    business.record_action(text, text, text, text),
    business.start_closure(text, text),
    business.close_account(text),
    business.change_owners(text, text[], jsonb)
    TO business_write;
-- What the reads of the module call.
GRANT EXECUTE ON FUNCTION business.attention(text, text), business.closure_facts(text),
    business.utc(timestamptz) TO business_read;

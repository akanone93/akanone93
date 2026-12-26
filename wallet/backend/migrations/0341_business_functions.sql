-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The only ways to change an account, a user or a change. Each takes the lock of the account
-- first, so two changes of one company happen one after the other (BUS-009).

CREATE FUNCTION business.suspend_member(p_account text, p_actor text, p_target text)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target business.member;
BEGIN
    PERFORM 1 FROM business.account WHERE id = p_account FOR UPDATE;
    -- One who was just suspended by the other learns why the other cannot be.
    IF NOT EXISTS (SELECT 1 FROM business.member m WHERE m.account_id = p_account
        AND m.party_id = p_actor AND m.administer AND m.state IN ('active', 'suspended')) THEN
        RETURN 'FORBIDDEN';
    END IF;
    SELECT m.* INTO target FROM business.member m
    WHERE m.account_id = p_account AND m.party_id = p_target;
    IF target.party_id IS NULL THEN
        RETURN 'NOT_FOUND';
    END IF;
    IF business.is_last_admin(p_account, p_target) THEN
        RETURN 'LAST_ADMINISTRATOR';
    END IF;
    IF NOT business.is_admin(p_account, p_actor) THEN
        RETURN 'FORBIDDEN';
    END IF;
    IF target.state = 'suspended' THEN
        RETURN 'ALREADY';
    ELSIF target.state <> 'active' THEN
        RETURN 'STATE';
    END IF;
    UPDATE business.member SET state = 'suspended', changed_by = p_actor
    WHERE account_id = p_account AND party_id = p_target;
    PERFORM business.drop_proposals(p_account, p_target);
    PERFORM business.later('end_sessions', p_account, p_target, NULL);
    PERFORM business.note(p_account, p_actor, 'user.suspended', p_target, NULL);
    RETURN 'OK';
END $$;

CREATE FUNCTION business.give_up(p_account text, p_party text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    me business.member;
BEGIN
    PERFORM 1 FROM business.account WHERE id = p_account FOR UPDATE;
    SELECT m.* INTO me FROM business.member m
    WHERE m.account_id = p_account AND m.party_id = p_party;
    IF me.party_id IS NULL OR me.state NOT IN ('invited', 'active', 'suspended') THEN
        RETURN 'NOT_FOUND';
    END IF;
    -- Nor may the last owner go: no company is left without one who answers for it. The lock
    -- of the account lets two who leave at once pass one after the other.
    IF business.is_last_admin(p_account, p_party) OR EXISTS (
        SELECT 1 FROM business.account a WHERE a.id = p_account
        AND p_party = ANY (a.owner_ids) AND NOT EXISTS (
            SELECT 1 FROM business.member m WHERE m.account_id = p_account
            AND m.party_id <> p_party AND m.party_id = ANY (a.owner_ids)
            AND m.state = 'active')) THEN
        RETURN 'LAST_ADMINISTRATOR';
    END IF;
    UPDATE business.member SET state = 'removed', changed_by = p_party
    WHERE account_id = p_account AND party_id = p_party;
    PERFORM business.drop_proposals(p_account, p_party);
    PERFORM business.later('end_sessions', p_account, p_party, NULL);
    IF me.relation_id IS NOT NULL THEN
        PERFORM business.later('end_relation', p_account, p_party, me.relation_id);
    END IF;
    PERFORM business.note(p_account, p_party, 'user.left', p_party, NULL);
    RETURN 'OK';
END $$;

-- Why a change of users cannot be made now; 'OK' if it can.
CREATE FUNCTION business.fits(p_account text, p_kind text, p_item text, p_payload jsonb)
RETURNS text LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target business.member;
BEGIN
    SELECT m.* INTO target FROM business.member m
    WHERE m.account_id = p_account AND m.party_id = p_item;
    IF p_kind = 'user_add' THEN
        RETURN CASE WHEN target.party_id IS NULL OR target.state IN ('removed', 'expired')
            THEN 'OK' ELSE 'STATE' END;
    END IF;
    IF target.party_id IS NULL OR target.state NOT IN ('invited', 'active', 'suspended') THEN
        RETURN 'NOT_FOUND';
    END IF;
    IF business.is_last_admin(p_account, p_item)
        AND (p_kind = 'user_remove' OR NOT (p_payload ->> 'administer')::boolean) THEN
        RETURN 'LAST_ADMINISTRATOR';
    END IF;
    RETURN 'OK';
END $$;

CREATE FUNCTION business.propose(p_id uuid, p_account text, p_kind text, p_item text,
    p_payload jsonb, p_proposer text, p_delay_seconds bigint) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company business.account;
    verdict text;
    due timestamptz;
    digest text;
BEGIN
    SELECT a.* INTO company FROM business.account a WHERE a.id = p_account FOR UPDATE;
    IF company.state IS DISTINCT FROM 'active' OR NOT business.is_admin(p_account, p_proposer)
        OR (company.mode = 'single_owner' AND NOT p_proposer = ANY (company.owner_ids)) THEN
        RETURN jsonb_build_object('outcome', 'FORBIDDEN');
    END IF;
    verdict := business.fits(p_account, p_kind, p_item, p_payload);
    IF verdict <> 'OK' THEN
        RETURN jsonb_build_object('outcome', verdict);
    END IF;
    IF EXISTS (SELECT 1 FROM business.change c WHERE c.account_id = p_account
        AND c.item = p_item AND c.state = 'waiting') THEN
        RETURN jsonb_build_object('outcome', 'CHANGE_WAITING');
    END IF;
    IF company.mode = 'single_owner' THEN
        -- Never below the lowest bound of `business.ownerChangeDelay` (§9).
        due := date_trunc('milliseconds', transaction_timestamp())
            + make_interval(secs => greatest(coalesce(p_delay_seconds, 0), 86400));
    END IF;
    digest := encode(sha256(convert_to(concat_ws('|', p_id, p_account, p_kind, p_item,
        p_payload::text), 'UTF8')), 'hex');
    INSERT INTO business.change (id, account_id, kind, item, payload, content_hash, proposer,
        state, effective_at)
    VALUES (p_id, p_account, p_kind, p_item, p_payload, digest, p_proposer, 'waiting', due);
    PERFORM business.note(p_account, p_proposer, 'change.asked', p_id::text, digest);
    RETURN jsonb_build_object('outcome', 'OK', 'hash', digest, 'effective_at',
        to_char(due AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'));
END $$;

-- Carries a waiting change out. Only the two functions below call it.
CREATE FUNCTION business.carry_out(p_change business.change, p_decider text) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target business.member;
    verdict text;
    body jsonb := p_change.payload;
    actor text := coalesce(p_decider, p_change.proposer);
BEGIN
    verdict := business.fits(p_change.account_id, p_change.kind, p_change.item, body);
    IF verdict <> 'OK' THEN
        RETURN verdict;
    END IF;
    SELECT m.* INTO target FROM business.member m
    WHERE m.account_id = p_change.account_id AND m.party_id = p_change.item;
    IF p_change.kind = 'user_remove' THEN
        UPDATE business.member SET state = 'removed', changed_by = actor
        WHERE account_id = p_change.account_id AND party_id = p_change.item;
        PERFORM business.drop_proposals(p_change.account_id, p_change.item);
        PERFORM business.later('end_sessions', p_change.account_id, p_change.item, NULL);
        IF target.relation_id IS NOT NULL THEN
            PERFORM business.later('end_relation', p_change.account_id, p_change.item,
                target.relation_id);
        END IF;
    ELSIF p_change.kind = 'user_add' THEN
        INSERT INTO business.member (account_id, party_id, state, approval_group, rights,
            administer, external, invited_until, changed_by)
        VALUES (p_change.account_id, p_change.item, 'invited', body ->> 'group',
            body -> 'rights', (body ->> 'administer')::boolean, (body ->> 'external')::boolean,
            transaction_timestamp() + make_interval(secs => (body ->> 'invite_seconds')::bigint),
            actor)
        ON CONFLICT (account_id, party_id) DO UPDATE SET state = 'invited',
            relation_id = NULL, approval_group = excluded.approval_group,
            rights = excluded.rights, administer = excluded.administer,
            external = excluded.external, invited_until = excluded.invited_until,
            changed_by = excluded.changed_by;
    ELSE
        UPDATE business.member SET
            state = CASE state WHEN 'suspended' THEN 'active' ELSE state END,
            approval_group = body ->> 'group', rights = body -> 'rights',
            administer = (body ->> 'administer')::boolean,
            external = (body ->> 'external')::boolean, changed_by = actor
        WHERE account_id = p_change.account_id AND party_id = p_change.item;
        IF target.relation_id IS NOT NULL THEN
            PERFORM business.later('sync_relation', p_change.account_id, p_change.item,
                target.relation_id);
        END IF;
    END IF;
    UPDATE business.change SET state = 'applied', decider = p_decider WHERE id = p_change.id;
    PERFORM business.recount(p_change.account_id, actor);
    PERFORM business.note(p_change.account_id, actor, 'change.applied', p_change.id::text,
        p_change.content_hash);
    RETURN 'APPLIED';
END $$;

CREATE FUNCTION business.told(p_outcome text, p_change business.change) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('outcome', p_outcome, 'account', (p_change).account_id,
        'change', (p_change).id, 'kind', (p_change).kind, 'item', (p_change).item,
        'effective_at', to_char((p_change).effective_at AT TIME ZONE 'UTC',
            'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
        'now', to_char(transaction_timestamp() AT TIME ZONE 'UTC',
            'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'));
$$;

CREATE FUNCTION business.decide_change(p_account text, p_change uuid, p_decider text,
    p_approve boolean, p_hash text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company business.account;
    found_change business.change;
BEGIN
    -- No answer is neither a yes nor a no.
    IF p_approve IS NULL THEN
        RAISE EXCEPTION 'a decision' USING ERRCODE = 'WC003';
    END IF;
    SELECT a.* INTO company FROM business.account a WHERE a.id = p_account FOR UPDATE;
    SELECT c.* INTO found_change FROM business.change c
    WHERE c.id = p_change AND c.account_id = p_account FOR UPDATE;
    IF found_change.id IS NULL THEN
        RETURN jsonb_build_object('outcome', 'NOT_FOUND');
    END IF;
    IF NOT business.is_admin(p_account, p_decider) THEN
        RETURN jsonb_build_object('outcome', 'FORBIDDEN');
    END IF;
    IF found_change.state <> 'waiting'
        OR NOT business.is_admin(p_account, found_change.proposer) THEN
        RETURN jsonb_build_object('outcome', 'NOT_OPEN');
    END IF;
    IF found_change.content_hash IS DISTINCT FROM p_hash THEN
        RETURN jsonb_build_object('outcome', 'CONTENT_CHANGED');
    END IF;
    IF NOT p_approve THEN
        UPDATE business.change SET state = 'refused', decider = p_decider WHERE id = p_change;
        PERFORM business.note(p_account, p_decider, 'change.refused', p_change::text, p_hash);
        RETURN business.told('REFUSED', found_change);
    END IF;
    -- A single owner waits; nobody shortens the wait.
    IF found_change.effective_at IS NOT NULL OR company.state <> 'active' THEN
        RETURN jsonb_build_object('outcome', 'FORBIDDEN');
    END IF;
    IF p_decider = found_change.proposer THEN
        RETURN jsonb_build_object('outcome', 'OWN');
    END IF;
    RETURN business.told(business.carry_out(found_change, p_decider), found_change);
END $$;

CREATE FUNCTION business.apply_due(p_change uuid) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company business.account;
    found_change business.change;
    verdict text;
BEGIN
    SELECT a.* INTO company FROM business.account a
    JOIN business.change c ON c.account_id = a.id WHERE c.id = p_change FOR UPDATE OF a;
    SELECT c.* INTO found_change FROM business.change c WHERE c.id = p_change FOR UPDATE;
    IF found_change.state IS DISTINCT FROM 'waiting'
        OR NOT coalesce(found_change.effective_at <= transaction_timestamp(), false)
        OR company.state <> 'active' THEN
        RETURN jsonb_build_object('outcome', 'NOT_OPEN');
    END IF;
    IF company.mode <> 'single_owner' THEN
        -- The company has become a team since: its second person decides (BUS-015).
        UPDATE business.change SET effective_at = NULL WHERE id = p_change;
        RETURN jsonb_build_object('outcome', 'NOT_OPEN');
    END IF;
    IF business.is_admin(company.id, found_change.proposer) THEN
        verdict := business.carry_out(found_change, NULL);
    ELSE
        verdict := 'FORBIDDEN';
    END IF;
    IF verdict <> 'APPLIED' THEN
        UPDATE business.change SET state = 'refused' WHERE id = p_change;
    END IF;
    RETURN business.told(verdict, found_change);
END $$;

CREATE FUNCTION business.withdraw_change(p_account text, p_change uuid, p_party text)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found_change business.change;
BEGIN
    PERFORM 1 FROM business.account WHERE id = p_account FOR UPDATE;
    SELECT c.* INTO found_change FROM business.change c
    WHERE c.id = p_change AND c.account_id = p_account;
    IF found_change.proposer IS DISTINCT FROM p_party THEN
        RETURN 'NOT_FOUND';
    END IF;
    IF NOT business.is_admin(p_account, p_party) THEN
        RETURN 'FORBIDDEN';
    END IF;
    IF found_change.state <> 'waiting' THEN
        RETURN 'NOT_OPEN';
    END IF;
    UPDATE business.change SET state = 'withdrawn' WHERE id = p_change;
    PERFORM business.note(p_account, p_party, 'change.withdrawn', p_change::text,
        found_change.content_hash);
    RETURN 'OK';
END $$;

CREATE FUNCTION business.accept_invitation(p_account text, p_party text, p_relation text)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company business.account;
    me business.member;
BEGIN
    SELECT a.* INTO company FROM business.account a WHERE a.id = p_account FOR UPDATE;
    SELECT m.* INTO me FROM business.member m
    WHERE m.account_id = p_account AND m.party_id = p_party;
    -- The same invitation accepted twice at once has made one user.
    IF me.state = 'active' AND me.relation_id = p_relation THEN
        RETURN 'ALREADY';
    END IF;
    IF company.state IS DISTINCT FROM 'active' OR me.state IS DISTINCT FROM 'invited'
        OR NOT me.invited_until > transaction_timestamp() THEN
        -- The relation that was just made gives nothing and ends again.
        IF me.party_id IS NOT NULL AND me.relation_id IS DISTINCT FROM p_relation THEN
            PERFORM business.later('end_relation', p_account, p_party, p_relation);
        END IF;
        RETURN 'INVALID';
    END IF;
    UPDATE business.member SET state = 'active', relation_id = p_relation, changed_by = p_party
    WHERE account_id = p_account AND party_id = p_party;
    PERFORM business.recount(p_account, p_party);
    PERFORM business.note(p_account, p_party, 'user.joined', p_party, NULL);
    RETURN 'OK';
END $$;

CREATE FUNCTION business.expire_invitations(p_limit integer) RETURNS integer
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    done integer;
BEGIN
    UPDATE business.member m SET state = 'expired', changed_by = 'system'
    FROM (SELECT account_id, party_id FROM business.member
        WHERE state = 'invited' AND invited_until <= transaction_timestamp()
        ORDER BY invited_until LIMIT p_limit FOR UPDATE SKIP LOCKED) AS due
    WHERE m.account_id = due.account_id AND m.party_id = due.party_id;
    GET DIAGNOSTICS done = ROW_COUNT;
    RETURN done;
END $$;

CREATE FUNCTION business.reset_administrator(p_account text, p_party text, p_first text,
    p_second text, p_single_owner boolean, p_rights jsonb, p_invite_seconds bigint)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company business.account;
    target business.member;
    now_state text;
BEGIN
    IF NOT coalesce(p_first ~ '^stf_' AND p_second ~ '^stf_' AND p_first <> p_second, false) THEN
        RAISE EXCEPTION 'two persons of the staff' USING ERRCODE = 'WC003';
    END IF;
    -- The staff gives the right to administer and none besides.
    IF p_rights IS DISTINCT FROM '[]'::jsonb THEN
        RAISE EXCEPTION 'the staff gives no right' USING ERRCODE = 'WC003';
    END IF;
    SELECT a.* INTO company FROM business.account a WHERE a.id = p_account FOR UPDATE;
    IF company.id IS NULL OR company.state = 'closed' THEN
        RETURN jsonb_build_object('outcome', 'NOT_FOUND');
    END IF;
    SELECT m.* INTO target FROM business.member m
    WHERE m.account_id = p_account AND m.party_id = p_party;
    IF target.external THEN
        RETURN jsonb_build_object('outcome', 'EXTERNAL');
    END IF;
    -- Looked at before anything is written; a suspended target counts, it becomes active.
    IF p_single_owner AND company.mode = 'team' AND (SELECT count(*)
        FROM business.member m WHERE m.account_id = p_account
        AND (m.state = 'active' OR (m.state = 'suspended' AND m.party_id = p_party))
        AND jsonb_path_exists(m.rights,
            '$[*].actions[*] ? (@ == "BUSINESS_ACTION_APPROVE")')) > 1 THEN
        RETURN jsonb_build_object('outcome', 'TEAM');
    END IF;
    IF target.party_id IS NULL OR target.state IN ('removed', 'expired') THEN
        INSERT INTO business.member (account_id, party_id, state, rights, administer,
            external, invited_until, changed_by)
        VALUES (p_account, p_party, 'invited', p_rights, true, false,
            transaction_timestamp() + make_interval(secs => p_invite_seconds), p_first)
        ON CONFLICT (account_id, party_id) DO UPDATE SET state = 'invited',
            relation_id = NULL, rights = excluded.rights, administer = true,
            approval_group = NULL, invited_until = excluded.invited_until,
            changed_by = excluded.changed_by;
        now_state := 'invited';
    ELSE
        UPDATE business.member SET administer = true, changed_by = p_first,
            state = CASE state WHEN 'suspended' THEN 'active' ELSE state END
        WHERE account_id = p_account AND party_id = p_party RETURNING state INTO now_state;
    END IF;
    IF p_single_owner AND company.mode = 'team' THEN
        UPDATE business.account SET mode = 'single_owner', changed_by = p_first,
            changed_second = p_second, etag = etag + 1 WHERE id = p_account;
    END IF;
    IF company.suspended_by = 'administrators' AND now_state = 'active' THEN
        UPDATE business.account SET state = 'active', suspended_by = NULL,
            changed_by = p_first, changed_second = p_second, etag = etag + 1
        WHERE id = p_account;
    END IF;
    PERFORM business.note(p_account, p_first, 'administrator.reset', p_party, NULL);
    PERFORM business.note(p_account, p_second, 'administrator.reset', p_party, NULL);
    RETURN jsonb_build_object('outcome', 'OK', 'state', now_state, 'mode',
        (SELECT a.mode FROM business.account a WHERE a.id = p_account));
END $$;

CREATE FUNCTION business.set_status(p_account text, p_suspend boolean, p_first text,
    p_second text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company business.account;
BEGIN
    SELECT a.* INTO company FROM business.account a WHERE a.id = p_account FOR UPDATE;
    IF company.id IS NULL THEN
        RETURN 'NOT_FOUND';
    END IF;
    IF p_suspend IS NULL OR (NOT p_suspend AND NOT coalesce(p_first ~ '^stf_', false)) THEN
        RAISE EXCEPTION 'two persons of the staff' USING ERRCODE = 'WC003';
    END IF;
    IF p_suspend THEN
        IF company.state NOT IN ('active', 'suspended') THEN
            RETURN 'STATE';
        END IF;
        UPDATE business.account SET state = 'suspended', suspended_by = 'staff',
            changed_by = p_first, changed_second = NULL, etag = etag + 1 WHERE id = p_account;
        PERFORM business.note(p_account, p_first, 'account.suspended', p_account, NULL);
        RETURN 'suspended';
    END IF;
    IF NOT coalesce(p_second ~ '^stf_' AND p_second <> p_first, false) THEN
        RAISE EXCEPTION 'two persons of the staff' USING ERRCODE = 'WC003';
    END IF;
    -- A restriction of the party ends where the party is restored, not here.
    IF company.state <> 'suspended' OR company.suspended_by = 'party'
        OR NOT EXISTS (SELECT 1 FROM business.member m WHERE m.account_id = p_account
            AND m.state = 'active' AND m.administer) THEN
        RETURN 'STATE';
    END IF;
    UPDATE business.account SET state = 'active', suspended_by = NULL, changed_by = p_first,
        changed_second = p_second, etag = etag + 1 WHERE id = p_account;
    PERFORM business.note(p_account, p_first, 'account.restored', p_account, NULL);
    PERFORM business.note(p_account, p_second, 'account.restored', p_account, NULL);
    RETURN (SELECT a.state FROM business.account a WHERE a.id = p_account);
END $$;

-- What `parties` tells of the organisation (business.md §3.1).
CREATE FUNCTION business.party_changed(p_party text, p_restricted boolean) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    -- An unknown answer restricts. The restriction is kept also where the account is already
    -- suspended for another reason, so ending that reason does not lift this one.
    UPDATE business.account SET
        party_restricted = coalesce(p_restricted, true),
        state = CASE WHEN coalesce(p_restricted, true) AND state = 'active' THEN 'suspended'
            WHEN NOT coalesce(p_restricted, true) AND suspended_by = 'party' THEN 'active'
            ELSE state END,
        suspended_by = CASE WHEN coalesce(p_restricted, true) AND state = 'active' THEN 'party'
            WHEN NOT coalesce(p_restricted, true) AND suspended_by = 'party' THEN NULL
            ELSE suspended_by END,
        changed_by = 'system', changed_second = NULL, etag = etag + 1
    WHERE party_id = p_party AND state <> 'closed'
        AND (party_restricted <> coalesce(p_restricted, true)
            OR (coalesce(p_restricted, true) AND state = 'active')
            OR (NOT coalesce(p_restricted, true) AND suspended_by = 'party'));
$$;

-- A relation that ended elsewhere ends the access; without an administrator the company stops.
CREATE FUNCTION business.relation_ended(p_relation text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    me business.member;
BEGIN
    PERFORM 1 FROM business.account a JOIN business.member m ON m.account_id = a.id
    WHERE m.relation_id = p_relation FOR UPDATE OF a;
    SELECT m.* INTO me FROM business.member m
    WHERE m.relation_id = p_relation AND m.state IN ('invited', 'active', 'suspended');
    IF me.party_id IS NULL THEN
        RETURN NULL;
    END IF;
    UPDATE business.member SET state = 'removed', changed_by = 'system'
    WHERE account_id = me.account_id AND party_id = me.party_id;
    PERFORM business.drop_proposals(me.account_id, me.party_id);
    PERFORM business.later('end_sessions', me.account_id, me.party_id, NULL);
    PERFORM business.note(me.account_id, 'system', 'user.relation_ended', me.party_id, NULL);
    UPDATE business.account SET state = 'suspended', suspended_by = 'administrators',
        changed_by = 'system', changed_second = NULL, etag = etag + 1
    WHERE id = me.account_id AND state = 'active' AND NOT EXISTS (
        SELECT 1 FROM business.member m WHERE m.account_id = me.account_id
        AND m.state = 'active' AND m.administer);
    RETURN jsonb_build_object('account', me.account_id, 'party', me.party_id);
END $$;

CREATE FUNCTION business.task_done(p_task uuid) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE business.task SET done = true WHERE id = p_task;
$$;

GRANT EXECUTE ON FUNCTION
    business.member_for(text, text, boolean),
    business.create_account(text, text, text, text, text[], jsonb),
    business.add_wallet(text, text),
    business.set_relations(text, text[], text[]),
    business.suspend_member(text, text, text),
    business.give_up(text, text),
    business.propose(uuid, text, text, text, jsonb, text, bigint),
    business.decide_change(text, uuid, text, boolean, text),
    business.apply_due(uuid),
    business.withdraw_change(text, uuid, text),
    business.accept_invitation(text, text, text),
    business.expire_invitations(integer),
    business.reset_administrator(text, text, text, text, boolean, jsonb, bigint),
    business.set_status(text, boolean, text, text),
    business.party_changed(text, boolean),
    business.relation_ended(text),
    business.task_done(uuid)
    TO business_write;

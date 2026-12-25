-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Death of a person (WAL-070) and closing a wallet (WAL-080, WAL-081).

-- Persons who have died. A row is never removed: death is final.
CREATE TABLE wallet.gone (
    party_id text PRIMARY KEY CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    cause_id uuid NOT NULL
);
SELECT kit.keep('wallet.gone', 'history');

-- A dead person gets no wallet and no place as holder. The shared lock waits for a death that
-- is being written, so the row is seen.
CREATE FUNCTION wallet.refuse_gone(p_party text) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock_shared(7362, hashtext(p_party));
    IF EXISTS (SELECT FROM wallet.gone AS g WHERE g.party_id = p_party) THEN
        RAISE EXCEPTION 'the person has died' USING ERRCODE = 'check_violation';
    END IF;
END;
$$;
CREATE FUNCTION wallet.guard_gone_holder() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state IN ('asked', 'active') THEN
        PERFORM wallet.refuse_gone(NEW.party_id);
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER holder_guard_gone BEFORE INSERT OR UPDATE ON wallet.holder
    FOR EACH ROW EXECUTE FUNCTION wallet.guard_gone_holder();
ALTER TABLE wallet.holder ENABLE ALWAYS TRIGGER holder_guard_gone;
CREATE FUNCTION wallet.guard_gone_owner() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM wallet.refuse_gone(NEW.owner_ref);
    RETURN NEW;
END;
$$;
CREATE TRIGGER wallet_guard_gone BEFORE INSERT ON wallet.wallet
    FOR EACH ROW EXECUTE FUNCTION wallet.guard_gone_owner();
ALTER TABLE wallet.wallet ENABLE ALWAYS TRIGGER wallet_guard_gone;

-- A block for a death is never lifted, whoever asks.
CREATE FUNCTION wallet.keep_death_block() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.source = 'party' AND OLD.reason_code = 'deceased'
        AND (NEW.state, NEW.side, NEW.source, NEW.reason_code, NEW.ends_at, NEW.wallet_id)
            IS DISTINCT FROM
            (OLD.state, OLD.side, OLD.source, OLD.reason_code, OLD.ends_at, OLD.wallet_id)
    THEN
        RAISE EXCEPTION 'a block for a death stays' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER restriction_keep_death BEFORE UPDATE ON wallet.restriction
    FOR EACH ROW EXECUTE FUNCTION wallet.keep_death_block();
ALTER TABLE wallet.restriction ENABLE ALWAYS TRIGGER restriction_keep_death;

-- Blocks outgoing money of the wallets of the person and ends the rights in wallets of others.
-- A joint wallet stays usable only if p_survivor is set and another holder is left. A repeat
-- returns nothing. A wallet that waits for the person is left waiting and is closed in time.
CREATE FUNCTION wallet.party_deceased(p_party text, p_survivor boolean)
RETURNS TABLE (wallet_id uuid, owner_ref text, was_restricted boolean)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    touched uuid[];
BEGIN
    PERFORM pg_advisory_xact_lock(7360, hashtext(p_party));
    PERFORM pg_advisory_xact_lock(7362, hashtext(p_party));
    INSERT INTO wallet.gone (party_id) VALUES (p_party) ON CONFLICT DO NOTHING;
    IF NOT FOUND THEN
        RETURN;
    END IF;
    SELECT array_agg(x.id ORDER BY x.id) INTO touched FROM (
        SELECT w.id FROM wallet.wallet AS w WHERE w.owner_ref = p_party AND w.state <> 'closed'
        UNION
        SELECT w.id FROM wallet.holder AS h JOIN wallet.wallet AS w ON w.id = h.wallet_id
            WHERE h.party_id = p_party AND h.state IN ('active', 'asked') AND w.state <> 'closed'
    ) AS x;
    PERFORM FROM wallet.wallet AS w WHERE w.id = ANY (touched) ORDER BY w.id FOR UPDATE;
    RETURN QUERY
    WITH blocked AS (
        SELECT w.id, w.owner_ref, EXISTS (SELECT FROM wallet.restriction AS r
                WHERE r.wallet_id = w.id AND r.state = 'active') AS was
        FROM wallet.wallet AS w
        WHERE w.id = ANY (touched)
            AND (w.owner_ref = p_party OR (w.purpose = 'joint' AND EXISTS (
                SELECT FROM wallet.holder AS h WHERE h.wallet_id = w.id AND h.party_id = p_party
                    AND h.holder_right = 'joint_holder' AND h.state = 'active')))
            AND NOT (p_survivor AND w.purpose = 'joint' AND w.state = 'active' AND EXISTS (
                SELECT FROM wallet.holder AS h WHERE h.wallet_id = w.id AND h.party_id <> p_party
                    AND h.state = 'active' AND h.holder_right IN ('owner', 'joint_holder')))
    ), added AS (
        INSERT INTO wallet.restriction (id, wallet_id, source, side, reason_code, reason_class,
                starts_at, set_by)
            SELECT gen_random_uuid(), b.id, 'party', 'outgoing', 'deceased', 'deceased',
                clock_timestamp(), 'wallets' FROM blocked AS b
    )
    SELECT b.id, b.owner_ref, b.was FROM blocked AS b ORDER BY b.id;
    UPDATE wallet.holder AS h SET state = 'ended', ended_at = clock_timestamp()
        FROM wallet.wallet AS w
        WHERE w.id = h.wallet_id AND h.party_id = p_party AND w.id = ANY (touched)
            AND (h.state = 'active' OR (h.state = 'asked' AND w.state = 'active'))
            AND (h.holder_right <> 'owner' OR (p_survivor AND w.purpose = 'joint'));
    UPDATE wallet.wallet AS w SET etag = w.etag + 1 WHERE w.id = ANY (touched);
END;
$$;

-- Locks a wallet that is to be closed. Outcomes: done, not_found, changed.
CREATE FUNCTION wallet.close_check(p_wallet uuid, p_etag bigint) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    w wallet.wallet%ROWTYPE;
BEGIN
    SELECT x.* INTO w FROM wallet.wallet AS x WHERE x.id = p_wallet FOR UPDATE;
    IF NOT FOUND OR w.state <> 'active' THEN
        RETURN 'not_found';
    END IF;
    IF w.etag <> p_etag THEN
        RETURN 'changed';
    END IF;
    RETURN 'done';
END;
$$;

-- What keeps a wallet open inside this module: holds and blocks of risk, orders and parties.
CREATE FUNCTION wallet.obstacles(p_wallet uuid) RETURNS TABLE (kind text, hold_id uuid)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT 'restriction', NULL::uuid WHERE EXISTS (SELECT FROM wallet.restriction AS r
        WHERE r.wallet_id = p_wallet AND r.state = 'active'
            AND r.source IN ('risk', 'order', 'party')
            AND (r.ends_at IS NULL OR r.ends_at > clock_timestamp()))
    UNION ALL
    SELECT 'hold', h.id FROM wallet.hold AS w JOIN ledger.hold AS h ON h.id = w.hold_id
        WHERE w.wallet_id = p_wallet AND h.state = 'active'
    LIMIT 100;
$$;

-- Closes a wallet whose account is closed and that nothing keeps open. The ledger closes only
-- an empty account without holds, so no money can be left (WAL-081). Outcomes: done, refused.
CREATE FUNCTION wallet.close(p_wallet uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM wallet.wallet AS w WHERE w.id = p_wallet AND w.state = 'active' FOR UPDATE;
    IF NOT FOUND OR EXISTS (SELECT FROM wallet.obstacles(p_wallet))
        OR NOT EXISTS (SELECT FROM wallet.wallet AS w JOIN ledger.account AS a
            ON a.id = w.account_id WHERE w.id = p_wallet AND a.status = 'closed')
    THEN
        RETURN 'refused';
    END IF;
    UPDATE wallet.wallet SET state = 'closed', closed_at = clock_timestamp(),
        etag = etag + 1 WHERE id = p_wallet;
    RETURN 'done';
END;
$$;

-- What a person who leaves has still to settle here (ClosureParticipant, WAL-082).
CREATE FUNCTION wallet.obligations(p_party text) RETURNS TABLE (kind text, item uuid)
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    RETURN QUERY
    WITH own AS (SELECT w.id, w.account_id, w.purpose FROM wallet.wallet AS w
        WHERE w.owner_ref = p_party AND w.state <> 'closed')
    SELECT x.kind, x.item FROM (
        SELECT 'balance'::text AS kind, o.id AS item FROM own AS o
            CROSS JOIN LATERAL ledger.balance_now(o.account_id) AS n WHERE n.booked <> 0
        UNION ALL
        SELECT 'hold', h.id FROM own AS o JOIN wallet.hold AS t ON t.wallet_id = o.id
            JOIN ledger.hold AS h ON h.id = t.hold_id WHERE h.state = 'active'
        UNION ALL
        SELECT 'restriction', o.id FROM own AS o WHERE EXISTS (SELECT FROM wallet.restriction AS r
            WHERE r.wallet_id = o.id AND r.state = 'active'
                AND r.source IN ('risk', 'order', 'party')
                AND (r.ends_at IS NULL OR r.ends_at > clock_timestamp()))
        UNION ALL
        SELECT 'joint', o.id FROM own AS o WHERE o.purpose = 'joint' AND EXISTS (
            SELECT FROM wallet.holder AS h WHERE h.wallet_id = o.id AND h.party_id <> p_party
                AND h.state = 'active')
        UNION ALL
        SELECT 'holder', w.id FROM wallet.holder AS h
            JOIN wallet.wallet AS w ON w.id = h.wallet_id
            WHERE h.party_id = p_party AND h.state = 'active' AND w.owner_ref <> p_party
                AND w.state <> 'closed'
        UNION ALL
        SELECT 'unclaimed', u.id FROM wallet.unclaimed AS u
            WHERE u.party_id = p_party AND u.state NOT IN ('due', 'withdrawn', 'paid')
    ) AS x ORDER BY x.kind, x.item LIMIT 1000;
END;
$$;

-- Locks every open wallet of a person in one order; no further one is opened meanwhile.
CREATE FUNCTION wallet.lock_of(p_party text) RETURNS TABLE (wallet_id uuid, account_id uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7360, hashtext(p_party));
    RETURN QUERY SELECT w.id, w.account_id FROM wallet.wallet AS w
        WHERE w.owner_ref = p_party AND w.state <> 'closed' ORDER BY w.id FOR UPDATE;
END;
$$;

-- As `close`, for a person who leaves: also a wallet that still waits. The holders stay, so
-- that the closed wallet stays readable (WAL-083). Outcomes: done, refused.
CREATE FUNCTION wallet.close_leaving(p_wallet uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    w wallet.wallet%ROWTYPE;
BEGIN
    SELECT x.* INTO w FROM wallet.wallet AS x WHERE x.id = p_wallet FOR UPDATE;
    IF NOT FOUND OR w.state = 'closed' OR EXISTS (SELECT FROM wallet.obstacles(p_wallet))
        OR w.purpose = 'joint' AND EXISTS (SELECT FROM wallet.holder AS h
            WHERE h.wallet_id = p_wallet AND h.party_id <> w.owner_ref AND h.state = 'active')
        OR NOT EXISTS (SELECT FROM ledger.account AS a
            WHERE a.id = w.account_id AND a.status = 'closed')
    THEN
        RETURN 'refused';
    END IF;
    UPDATE wallet.wallet SET state = 'closed', closed_at = clock_timestamp(),
        etag = etag + 1 WHERE id = p_wallet;
    RETURN 'done';
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON wallet.gone FROM wallet_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA wallet FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    wallet.party_deceased(text, boolean), wallet.close_check(uuid, bigint),
    wallet.obstacles(uuid), wallet.close(uuid), wallet.obligations(text), wallet.lock_of(text),
    wallet.close_leaving(uuid)
    TO wallet_write;
GRANT EXECUTE ON FUNCTION wallet.obstacles(uuid), wallet.obligations(text) TO wallet_read;

-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The only ways to change wallets.

-- Outcomes: done, existing, key_reused, limit, number (taken; choose another).
CREATE FUNCTION wallet.open(
    p_id uuid, p_kind text, p_purpose text, p_owner text, p_currency text, p_number text,
    p_signing text, p_key uuid, p_class text, p_hash bytea, p_max integer,
    p_parties text[], p_rights text[], p_relations text[], p_states text[],
    OUT outcome text, OUT wallet_id uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    one wallet.wallet%ROWTYPE;
    waits boolean := 'asked' = ANY (p_states);
BEGIN
    -- One opening at a time for each owner, so that the count holds (WAL-003).
    PERFORM pg_advisory_xact_lock(7360, hashtext(p_owner));
    SELECT w.* INTO one FROM wallet.wallet AS w WHERE w.open_key = p_key;
    IF FOUND THEN
        wallet_id := one.id;
        outcome := CASE WHEN (one.kind, one.purpose, one.owner_ref, one.currency,
                one.signing, one.opening_class, one.opening_hash)
            = (p_kind, p_purpose, p_owner, p_currency, p_signing, p_class, p_hash)
            AND (SELECT count(*) FROM wallet.holder AS h WHERE h.wallet_id = one.id
                    AND (h.party_id, h.holder_right) IN (SELECT * FROM unnest(p_parties, p_rights)))
                = cardinality(p_parties)
            THEN 'existing' ELSE 'key_reused' END;
        RETURN;
    END IF;
    SELECT w.* INTO one FROM wallet.wallet AS w
        WHERE w.owner_ref = p_owner AND w.kind = p_kind AND w.purpose = p_purpose
            AND w.currency = p_currency AND w.purpose IN ('main', 'group', 'float')
            AND w.state <> 'closed';
    IF FOUND THEN
        wallet_id := one.id;
        outcome := 'existing';
        RETURN;
    END IF;
    IF p_kind = 'customer' AND (SELECT count(*) FROM wallet.wallet AS w
            WHERE w.owner_ref = p_owner AND w.kind = 'customer' AND w.state <> 'closed') >= p_max
    THEN
        outcome := 'limit';
        RETURN;
    END IF;
    INSERT INTO wallet.wallet (id, kind, purpose, owner_ref, currency, number, state, signing,
            open_key, opening_class, opening_hash, activated_at)
        VALUES (p_id, p_kind, p_purpose, p_owner, p_currency, p_number,
            CASE WHEN waits THEN 'pending' ELSE 'active' END, p_signing, p_key, p_class, p_hash,
            CASE WHEN waits THEN NULL ELSE date_trunc('milliseconds', clock_timestamp()) END)
        ON CONFLICT (number) DO NOTHING;
    IF NOT FOUND THEN
        outcome := 'number';
        RETURN;
    END IF;
    INSERT INTO wallet.holder (wallet_id, party_id, holder_right, relation_id, state, accepted_at)
        SELECT p_id, u.party, u.what, u.relation, u.state,
            CASE WHEN u.state = 'active' THEN clock_timestamp() END
        FROM unnest(p_parties, p_rights, p_relations, p_states) AS u(party, what, relation, state);
    wallet_id := p_id;
    outcome := 'done';
END;
$$;

CREATE FUNCTION wallet.set_account(p_wallet uuid, p_account uuid) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE wallet.wallet SET account_id = p_account WHERE id = p_wallet AND account_id IS NULL;
$$;

-- Outcomes: activated, waiting, closed, not_found. An invitation that is older than p_max_age,
-- answered already or never made is not found (WAL-004, WAL-040).
CREATE FUNCTION wallet.answer(p_wallet uuid, p_party text, p_accept boolean, p_max_age interval)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM wallet.wallet AS w WHERE w.id = p_wallet AND w.state = 'pending'
        AND w.opened_at + p_max_age > clock_timestamp() FOR UPDATE;
    IF NOT FOUND THEN
        RETURN 'not_found';
    END IF;
    UPDATE wallet.holder SET state = CASE WHEN p_accept THEN 'active' ELSE 'declined' END,
            accepted_at = CASE WHEN p_accept THEN clock_timestamp() END
        WHERE wallet_id = p_wallet AND party_id = p_party AND state = 'asked';
    IF NOT FOUND THEN
        RETURN 'not_found';
    END IF;
    IF NOT p_accept THEN
        UPDATE wallet.wallet SET state = 'closed', closed_at = clock_timestamp(),
            etag = etag + 1 WHERE id = p_wallet;
        RETURN 'closed';
    END IF;
    IF EXISTS (SELECT FROM wallet.holder WHERE wallet_id = p_wallet AND state = 'asked') THEN
        RETURN 'waiting';
    END IF;
    UPDATE wallet.wallet SET state = 'active', activated_at = clock_timestamp(),
        etag = etag + 1 WHERE id = p_wallet;
    RETURN 'activated';
END;
$$;

-- Closes pending wallets whose time has passed, the oldest first (WAL-004).
CREATE FUNCTION wallet.sweep_pending(p_max_age interval, p_most integer)
RETURNS TABLE (wallet_id uuid, account_id uuid, owner_ref text)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH due AS (SELECT w.id FROM wallet.wallet AS w WHERE w.state = 'pending'
        AND w.opened_at + p_max_age <= clock_timestamp()
        ORDER BY w.opened_at LIMIT p_most FOR UPDATE SKIP LOCKED)
    UPDATE wallet.wallet AS w SET state = 'closed', closed_at = clock_timestamp(),
        etag = w.etag + 1 FROM due WHERE w.id = due.id
    RETURNING w.id, w.account_id, w.owner_ref;
$$;

-- Locks the wallets of a payment until it ends and checks each (WAL-023, WAL-031, WAL-041,
-- WAL-043). Outcomes: done, not_found, pending, restricted (with the class), approval.
-- p_approvers are the persons whose confirmation the caller has checked.
CREATE FUNCTION wallet.check_use(
    p_wallets uuid[], p_outgoing boolean[], p_incoming boolean[], p_approvers text[],
    OUT outcome text, OUT reason_class text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    one record;
    w wallet.wallet%ROWTYPE;
    named integer;
    confirmed integer;
BEGIN
    PERFORM FROM wallet.wallet AS x WHERE x.id = ANY (p_wallets) ORDER BY x.id FOR SHARE;
    FOR one IN SELECT u.id, bool_or(u.outs) AS outs, bool_or(u.ins) AS ins
        FROM unnest(p_wallets, p_outgoing, p_incoming) AS u(id, outs, ins)
        GROUP BY u.id ORDER BY u.id
    LOOP
        SELECT x.* INTO w FROM wallet.wallet AS x WHERE x.id = one.id;
        IF NOT FOUND OR w.state = 'closed' THEN
            outcome := 'not_found';
            RETURN;
        END IF;
        IF w.state = 'pending' THEN
            outcome := 'pending';
            RETURN;
        END IF;
        SELECT r.reason_class INTO reason_class FROM wallet.restriction AS r
            WHERE r.wallet_id = w.id AND r.state = 'active' AND r.starts_at <= clock_timestamp()
                AND (r.ends_at IS NULL OR r.ends_at > clock_timestamp())
                AND ((one.outs AND r.side IN ('outgoing', 'both'))
                    OR (one.ins AND r.side IN ('incoming', 'both')))
            ORDER BY (r.reason_class = 'under_review') DESC, r.starts_at, r.id LIMIT 1;
        IF FOUND THEN
            outcome := 'restricted';
            RETURN;
        END IF;
        IF one.outs AND w.purpose = 'child' AND NOT EXISTS (SELECT FROM wallet.holder AS h
                WHERE h.wallet_id = w.id AND h.holder_right = 'guardian' AND h.state = 'active')
        THEN
            outcome := 'restricted';
            reason_class := 'guardian_missing';
            RETURN;
        END IF;
        IF one.outs AND w.purpose = 'joint' THEN
            SELECT count(*), count(*) FILTER (WHERE h.party_id = ANY (p_approvers))
                INTO named, confirmed FROM wallet.holder AS h
                WHERE h.wallet_id = w.id AND h.state = 'active'
                    AND h.holder_right IN ('owner', 'joint_holder');
            IF confirmed = 0 OR (w.signing = 'all' AND confirmed < named) THEN
                outcome := 'approval';
                RETURN;
            END IF;
        END IF;
    END LOOP;
    outcome := 'done';
    reason_class := NULL;
END;
$$;

CREATE FUNCTION wallet.note_hold(p_hold uuid, p_wallet uuid, p_reason text) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO wallet.hold (hold_id, wallet_id, reason_code) VALUES (p_hold, p_wallet, p_reason)
        ON CONFLICT (hold_id) DO NOTHING;
$$;

CREATE FUNCTION wallet.note_carried(p_operation text, p_module text, p_key text) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO wallet.carried (operation, module, key) VALUES (p_operation, p_module, p_key)
        ON CONFLICT DO NOTHING;
$$;

-- Outcomes: done, not_found, review (the date is missing or too far ahead) (WAL-030, WAL-034).
CREATE FUNCTION wallet.restrict(
    p_id uuid, p_wallet uuid, p_source text, p_side text, p_code text, p_class text,
    p_order text, p_ends timestamptz, p_review date, p_by text, p_review_days integer)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    -- Waits for every payment that has checked this wallet, and holds back later ones.
    PERFORM FROM wallet.wallet AS w WHERE w.id = p_wallet AND w.state <> 'closed' FOR UPDATE;
    IF NOT FOUND THEN
        RETURN 'not_found';
    END IF;
    IF p_source IN ('staff', 'risk', 'order') AND (p_review IS NULL
        OR p_review < current_date OR p_review > current_date + p_review_days)
    THEN
        RETURN 'review';
    END IF;
    INSERT INTO wallet.restriction (id, wallet_id, source, side, reason_code, reason_class,
            order_ref, starts_at, ends_at, review_on, set_by)
        VALUES (p_id, p_wallet, p_source, p_side, p_code, p_class, p_order, clock_timestamp(),
            p_ends, p_review, p_by);
    UPDATE wallet.wallet SET etag = etag + 1 WHERE id = p_wallet;
    RETURN 'done';
END;
$$;

-- Outcomes: done, repeat, not_found, other_source (also a missing second signature).
CREATE FUNCTION wallet.lift(p_id uuid, p_source text, p_by text, p_second text, p_change text,
    OUT outcome text, OUT wallet_id uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    one wallet.restriction%ROWTYPE;
BEGIN
    SELECT r.wallet_id INTO wallet_id FROM wallet.restriction AS r WHERE r.id = p_id;
    IF NOT FOUND THEN
        outcome := 'not_found';
        RETURN;
    END IF;
    PERFORM FROM wallet.wallet AS w WHERE w.id = wallet_id FOR UPDATE;
    SELECT r.* INTO one FROM wallet.restriction AS r WHERE r.id = p_id;
    IF one.source IS DISTINCT FROM p_source THEN
        outcome := 'other_source';
    ELSIF one.state = 'lifted' THEN
        outcome := 'repeat';
    ELSIF one.source IN ('staff', 'risk', 'order') AND (p_second IS NULL OR p_change IS NULL
        OR p_second = p_by OR p_by !~ '^stf_' OR p_second !~ '^stf_')
    THEN
        outcome := 'other_source';
    ELSE
        UPDATE wallet.restriction SET state = 'lifted', lifted_by = p_by, second_by = p_second,
            change_ref = p_change WHERE id = p_id;
        UPDATE wallet.wallet SET etag = etag + 1 WHERE id = wallet_id;
        outcome := 'done';
    END IF;
END;
$$;

-- Outcomes: done, not_found, approval. Any one holder raises to `all` at once; lowering needs
-- every holder (WAL-042).
CREATE FUNCTION wallet.set_signing(p_wallet uuid, p_party text, p_signing text,
    p_approvers text[])
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM wallet.wallet AS w WHERE w.id = p_wallet AND w.purpose = 'joint'
        AND w.state = 'active' AND EXISTS (SELECT FROM wallet.holder AS h
            WHERE h.wallet_id = w.id AND h.party_id = p_party AND h.state = 'active'
                AND h.holder_right IN ('owner', 'joint_holder')) FOR UPDATE;
    IF NOT FOUND THEN
        RETURN 'not_found';
    END IF;
    IF p_signing <> 'all' AND EXISTS (SELECT FROM wallet.holder AS h
        WHERE h.wallet_id = p_wallet AND h.state = 'active'
            AND h.holder_right IN ('owner', 'joint_holder')
            AND h.party_id <> ALL (p_approvers))
    THEN
        RETURN 'approval';
    END IF;
    UPDATE wallet.wallet SET signing = p_signing, etag = etag + 1 WHERE id = p_wallet;
    RETURN 'done';
END;
$$;

REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA wallet FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    wallet.open(uuid, text, text, text, text, text, text, uuid, text, bytea, integer, text[],
        text[], text[], text[]),
    wallet.set_account(uuid, uuid), wallet.answer(uuid, text, boolean, interval),
    wallet.sweep_pending(interval, integer),
    wallet.check_use(uuid[], boolean[], boolean[], text[]),
    wallet.note_hold(uuid, uuid, text), wallet.note_carried(text, text, text),
    wallet.restrict(uuid, uuid, text, text, text, text, text, timestamptz, date, text, integer),
    wallet.lift(uuid, text, text, text, text), wallet.set_signing(uuid, text, text, text[])
    TO wallet_write;

-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The pot of a savings goal and the deposit of an agent (wallets.md §15.1). A pot belongs to the
-- person who saves, and the database itself lets its money go only to wallets of that person.
ALTER TABLE wallet.wallet DROP CONSTRAINT wallet_kind_purpose;
ALTER TABLE wallet.wallet ADD CONSTRAINT wallet_kind_purpose CHECK (
    (kind = 'customer' AND purpose IN ('main', 'extra', 'joint', 'child')
        AND left(owner_ref, 4) = 'pty_')
    OR (kind = 'pot' AND purpose = 'goal' AND left(owner_ref, 4) = 'pty_')
    OR (kind = 'merchant' AND purpose = 'main' AND left(owner_ref, 4) = 'mer_')
    OR (kind = 'company' AND purpose IN ('main', 'extra') AND left(owner_ref, 4) = 'biz_')
    OR (kind = 'group' AND purpose = 'group' AND left(owner_ref, 4) = 'grp_')
    OR (kind = 'agent_float' AND purpose = 'float' AND left(owner_ref, 4) = 'agt_')
    OR (kind = 'agent_float' AND purpose = 'deposit' AND left(owner_ref, 4) = 'pty_'));
DROP INDEX wallet.wallet_one;
CREATE UNIQUE INDEX wallet_one ON wallet.wallet (owner_ref, kind, purpose, currency)
    WHERE purpose IN ('main', 'group', 'float', 'deposit') AND state <> 'closed';

CREATE OR REPLACE FUNCTION wallet.open(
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
            AND w.currency = p_currency AND w.purpose IN ('main', 'group', 'float', 'deposit')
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

CREATE OR REPLACE FUNCTION wallet.succeed(p_old uuid, p_id uuid, p_number text,
    OUT word text, OUT successor uuid, OUT kind text, OUT owner text, OUT to_currency text,
    OUT old_amount bigint, OUT new_amount bigint, OUT account uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    w wallet.wallet%ROWTYPE;
    r wallet.replacement%ROWTYPE;
BEGIN
    word := 'nothing';
    SELECT x.* INTO w FROM wallet.wallet AS x WHERE x.id = p_old FOR UPDATE;
    IF NOT FOUND THEN
        RETURN;
    END IF;
    SELECT c.new_wallet, c.old_amount, c.new_amount INTO successor, old_amount, new_amount
        FROM wallet.conversion AS c WHERE c.old_wallet = p_old;
    SELECT x.* INTO r FROM wallet.replacement AS x
        WHERE x.from_currency = w.currency AND x.in_force_on <= current_date;
    to_currency := r.to_currency;
    IF successor IS NOT NULL THEN
        word := 'before';
        RETURN;
    END IF;
    IF r.from_currency IS NULL OR w.state = 'closed' THEN
        RETURN;
    END IF;
    kind := w.kind;
    owner := w.owner_ref;
    account := w.account_id;
    SELECT n.booked INTO old_amount FROM ledger.balance_now(w.account_id) AS n;
    IF w.state <> 'active' OR old_amount IS NULL OR old_amount < 0
        OR EXISTS (SELECT FROM wallet.restriction AS x
            WHERE x.wallet_id = p_old AND x.state = 'active'
                AND (x.ends_at IS NULL OR x.ends_at > clock_timestamp()))
        OR EXISTS (SELECT FROM wallet.hold AS t JOIN ledger.hold AS h ON h.id = t.hold_id
            WHERE t.wallet_id = p_old AND h.state = 'active')
        OR EXISTS (SELECT FROM wallet.activity AS a
            WHERE a.wallet_id = p_old AND a.dormant_on IS NOT NULL)
        OR EXISTS (SELECT FROM wallet.gone AS g WHERE g.party_id = w.owner_ref)
    THEN
        word := 'held';
        RETURN;
    END IF;
    new_amount := wallet.converted(old_amount, r.numerator, r.denominator, r.rounding);
    SELECT x.id INTO successor FROM wallet.wallet AS x
        WHERE x.owner_ref = w.owner_ref AND x.kind = w.kind AND x.purpose = w.purpose
            AND x.currency = r.to_currency AND x.state = 'active'
            AND w.purpose IN ('main', 'group', 'float', 'deposit');
    IF successor IS NOT NULL THEN
        word := 'ready';
        RETURN;
    END IF;
    INSERT INTO wallet.wallet (id, kind, purpose, owner_ref, currency, number, state, signing,
            open_key, opening_class, opening_hash, activated_at)
        VALUES (p_id, w.kind, w.purpose, w.owner_ref, r.to_currency, p_number, 'active',
            w.signing, gen_random_uuid(), 'replacement', sha256(uuid_send(p_old)),
            date_trunc('milliseconds', clock_timestamp()))
        ON CONFLICT (number) DO NOTHING;
    IF NOT FOUND THEN
        word := 'number';
        RETURN;
    END IF;
    INSERT INTO wallet.holder (wallet_id, party_id, holder_right, relation_id, state,
            accepted_at)
        SELECT p_id, h.party_id, h.holder_right, h.relation_id, h.state, h.accepted_at
        FROM wallet.holder AS h WHERE h.wallet_id = p_old AND h.state = 'active';
    INSERT INTO wallet.activity (wallet_id, acted_on)
        SELECT p_id, a.acted_on FROM wallet.activity AS a WHERE a.wallet_id = p_old
        ON CONFLICT (wallet_id) DO UPDATE SET acted_on = excluded.acted_on;
    successor := p_id;
    word := 'made';
END;
$$;

CREATE OR REPLACE FUNCTION wallet.check_use(
    p_wallets uuid[], p_outgoing boolean[], p_incoming boolean[], p_approvers text[],
    p_holders boolean, OUT outcome text, OUT reason_class text)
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
        -- The money of a goal moves only from and to wallets of the same owner. Without another
        -- wallet only the institution gives to it: interest, or what it gives back.
        IF w.kind = 'pot' AND (EXISTS (SELECT FROM unnest(p_wallets) AS u(id)
                JOIN wallet.wallet AS x ON x.id = u.id
                WHERE x.owner_ref <> w.owner_ref OR x.kind NOT IN ('customer', 'pot'))
            OR (one.outs AND NOT EXISTS (SELECT FROM unnest(p_wallets) AS u(id)
                WHERE u.id <> w.id)))
        THEN
            outcome := 'restricted';
            reason_class := 'own_wallets_only';
            RETURN;
        END IF;
        IF one.outs AND EXISTS (SELECT FROM wallet.activity AS a
                WHERE a.wallet_id = w.id AND a.dormant_on IS NOT NULL)
        THEN
            outcome := 'dormant';
            RETURN;
        END IF;
        IF one.outs AND w.purpose = 'child' AND NOT EXISTS (SELECT FROM wallet.holder AS h
                WHERE h.wallet_id = w.id AND h.holder_right = 'guardian' AND h.state = 'active')
        THEN
            outcome := 'restricted';
            reason_class := 'guardian_missing';
            RETURN;
        END IF;
        IF p_holders AND one.outs AND w.purpose = 'joint' THEN
            SELECT count(*), count(*) FILTER (WHERE h.party_id = ANY (p_approvers))
                INTO named, confirmed FROM wallet.holder AS h
                WHERE h.wallet_id = w.id AND h.state = 'active'
                    AND h.holder_right IN ('owner', 'joint_holder');
            IF confirmed = 0 OR (w.signing = 'all' AND confirmed < named) THEN
                outcome := 'approval';
                RETURN;
            END IF;
        END IF;
        IF p_holders AND one.outs AND (w.owner_ref = ANY (p_approvers)
            OR EXISTS (SELECT FROM wallet.holder AS h WHERE h.wallet_id = w.id
                AND h.state = 'active' AND h.holder_right IN ('owner', 'joint_holder')
                AND h.party_id = ANY (p_approvers)))
        THEN
            UPDATE wallet.activity AS a SET acted_on = current_date
                WHERE a.wallet_id = w.id AND a.acted_on < current_date;
        END IF;
    END LOOP;
    outcome := 'done';
    reason_class := NULL;
END;
$$;

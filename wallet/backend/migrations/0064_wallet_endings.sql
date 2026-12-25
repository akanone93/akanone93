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

-- Replacement of a currency (WAL-091). The terms are fixed once.
CREATE TABLE wallet.replacement (
    from_currency text PRIMARY KEY CHECK (from_currency ~ '^[A-Z]{3}$'),
    to_currency text NOT NULL CHECK (to_currency ~ '^[A-Z]{3}$'),
    -- One minor unit of the old currency is numerator/denominator minor units of the new.
    numerator bigint NOT NULL CHECK (numerator > 0),
    denominator bigint NOT NULL CHECK (denominator > 0),
    rounding text NOT NULL CHECK (rounding IN ('half_up', 'half_even', 'down', 'up')),
    in_force_on date NOT NULL,
    cause_id uuid NOT NULL,
    CHECK (from_currency <> to_currency)
);
SELECT kit.keep('wallet.replacement', 'history');

CREATE TABLE wallet.conversion (
    old_wallet uuid PRIMARY KEY REFERENCES wallet.wallet (id),
    new_wallet uuid NOT NULL REFERENCES wallet.wallet (id),
    from_currency text NOT NULL REFERENCES wallet.replacement (from_currency),
    old_amount bigint NOT NULL CHECK (old_amount >= 0),
    new_amount bigint NOT NULL CHECK (new_amount >= 0),
    journal_id uuid UNIQUE,
    cause_id uuid NOT NULL,
    CHECK (new_wallet <> old_wallet),
    CHECK ((journal_id IS NULL) = (old_amount = 0))
);
CREATE INDEX conversion_of_currency ON wallet.conversion (from_currency);
CREATE INDEX wallet_of_currency ON wallet.wallet (currency, id) WHERE state <> 'closed';
SELECT kit.keep('wallet.conversion', 'history');

CREATE FUNCTION wallet.converted(p_old bigint, p_num bigint, p_den bigint, p_rounding text)
RETURNS bigint LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT (q + CASE WHEN r = 0 THEN 0
            WHEN p_rounding = 'up' THEN 1
            WHEN p_rounding = 'half_up' AND 2 * r >= p_den THEN 1
            WHEN p_rounding = 'half_even'
                AND (2 * r > p_den OR 2 * r = p_den AND mod(q, 2) = 1) THEN 1
            ELSE 0 END)::bigint
    FROM (SELECT div(p_old::numeric * p_num, p_den) AS q,
        mod(p_old::numeric * p_num, p_den) AS r) AS x;
$$;

-- No wallet is opened in a currency that is replaced (WAL-092).
CREATE FUNCTION wallet.in_force() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT FROM wallet.replacement AS r
        WHERE r.from_currency = NEW.currency AND r.in_force_on <= current_date)
    THEN
        RAISE EXCEPTION 'the currency is replaced' USING ERRCODE = 'check_violation',
            CONSTRAINT = 'wallet_currency_in_force';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER wallet_in_force BEFORE INSERT ON wallet.wallet
    FOR EACH ROW EXECUTE FUNCTION wallet.in_force();

-- Outcomes: done, same, differs.
CREATE FUNCTION wallet.fix_replacement(p_from text, p_to text, p_num bigint, p_den bigint,
    p_rounding text, p_day text)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO wallet.replacement (from_currency, to_currency, numerator, denominator,
            rounding, in_force_on)
        VALUES (p_from, p_to, p_num, p_den, p_rounding, p_day::date)
        ON CONFLICT (from_currency) DO NOTHING;
    IF FOUND THEN
        RETURN 'done';
    END IF;
    RETURN (SELECT CASE WHEN (r.to_currency, r.numerator, r.denominator, r.rounding,
            r.in_force_on) = (p_to, p_num, p_den, p_rounding, p_day::date)
        THEN 'same' ELSE 'differs' END
        FROM wallet.replacement AS r WHERE r.from_currency = p_from);
END;
$$;

-- Locks a wallet of a replaced currency and finds or makes its successor. A wallet with
-- anything that binds its money is held. Outcomes: ready, made, before, held, number, nothing.
CREATE FUNCTION wallet.succeed(p_old uuid, p_id uuid, p_number text,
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
            AND w.purpose IN ('main', 'group', 'float');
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

-- Records that a wallet is carried over and closes it. The journal debits the old wallet and
-- credits the successor with the converted amount, both against `1400`, or nothing is kept.
CREATE FUNCTION wallet.carried(p_old uuid, p_new uuid, p_journal uuid)
RETURNS void LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    w wallet.wallet%ROWTYPE;
    n wallet.wallet%ROWTYPE;
    r wallet.replacement%ROWTYPE;
    units bigint := 0;
    converted bigint := 0;
    lines integer;
    fit integer;
BEGIN
    SELECT x.* INTO w FROM wallet.wallet AS x WHERE x.id = p_old FOR UPDATE;
    SELECT x.* INTO n FROM wallet.wallet AS x WHERE x.id = p_new FOR UPDATE;
    SELECT x.* INTO r FROM wallet.replacement AS x
        WHERE x.from_currency = w.currency AND x.in_force_on <= current_date;
    IF r.from_currency IS NULL OR w.state <> 'active' OR n.state <> 'active'
        OR (n.owner_ref, n.kind, n.currency) IS DISTINCT FROM (w.owner_ref, w.kind, r.to_currency)
        OR NOT EXISTS (SELECT FROM ledger.account AS a
            WHERE a.id = w.account_id AND a.status = 'closed')
    THEN
        RAISE EXCEPTION 'not carried' USING ERRCODE = 'check_violation';
    END IF;
    IF p_journal IS NOT NULL THEN
        SELECT l.amount INTO units FROM ledger.line AS l
            WHERE l.journal_id = p_journal AND l.account_id = w.account_id
                AND l.currency = w.currency AND l.side = 'debit';
        converted := wallet.converted(units, r.numerator, r.denominator, r.rounding);
        lines := CASE WHEN converted = 0 THEN 2 ELSE 4 END;
        SELECT count(*) INTO fit FROM ledger.line AS l
            JOIN ledger.account AS a ON a.id = l.account_id
            WHERE l.journal_id = p_journal AND (
                a.id = w.account_id AND l.side = 'debit' AND l.amount = units
                OR a.code = '1400' AND a.owner_ref IS NULL AND l.side = 'credit'
                    AND l.currency = w.currency AND l.amount = units
                OR a.code = '1400' AND a.owner_ref IS NULL AND l.side = 'debit'
                    AND l.currency = n.currency AND l.amount = converted
                OR a.id = n.account_id AND l.side = 'credit' AND l.amount = converted);
        IF units IS NULL OR fit <> lines OR NOT EXISTS (SELECT FROM ledger.journal AS j
            WHERE j.id = p_journal AND j.kind = 'currency_replacement'
                AND j.line_count = lines AND j.reverses IS NULL)
        THEN
            RAISE EXCEPTION 'the journal does not fit' USING ERRCODE = 'check_violation';
        END IF;
    END IF;
    -- A closed account holds nothing, so the debit above took all of it.
    INSERT INTO wallet.conversion (old_wallet, new_wallet, from_currency, old_amount,
            new_amount, journal_id)
        VALUES (p_old, p_new, w.currency, units, converted, p_journal);
    UPDATE wallet.wallet SET state = 'closed', closed_at = clock_timestamp(),
        etag = etag + 1 WHERE id = p_old;
END;
$$;

-- The proof of a replacement: how much was carried, what the rounding added, in
-- denominator-ths of a new minor unit, and how many wallets are left.
CREATE FUNCTION wallet.replacement_proof(p_from text,
    OUT carried bigint, OUT old_total text, OUT new_total text, OUT rounded text,
    OUT remaining bigint)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT count(*), coalesce(sum(c.old_amount), 0)::text,
        coalesce(sum(c.new_amount), 0)::text,
        coalesce(sum(c.new_amount::numeric * r.denominator
            - c.old_amount::numeric * r.numerator), 0)::text,
        (SELECT count(*) FROM wallet.wallet AS w
            WHERE w.currency = p_from AND w.state <> 'closed')
    FROM wallet.conversion AS c JOIN wallet.replacement AS r
        ON r.from_currency = c.from_currency
    WHERE c.from_currency = p_from;
$$;

REVOKE INSERT, UPDATE, DELETE ON wallet.replacement, wallet.conversion FROM wallet_write;
REVOKE ALL ON FUNCTION wallet.fix_replacement(text, text, bigint, bigint, text, text),
    wallet.succeed(uuid, uuid, text), wallet.carried(uuid, uuid, uuid),
    wallet.replacement_proof(text) FROM PUBLIC;
GRANT SELECT ON wallet.replacement, wallet.conversion TO wallet_write, wallet_read;
GRANT EXECUTE ON FUNCTION wallet.fix_replacement(text, text, bigint, bigint, text, text),
    wallet.succeed(uuid, uuid, text), wallet.carried(uuid, uuid, uuid)
    TO wallet_write;
GRANT EXECUTE ON FUNCTION wallet.replacement_proof(text) TO wallet_write, wallet_read;

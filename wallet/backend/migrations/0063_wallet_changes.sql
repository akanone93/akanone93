-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Restrictions to an amount (WAL-033), the smallest balance (WAL-023), changes of holders
-- (WAL-040 to WAL-042) and the first answer of a request of the interface.

ALTER TABLE wallet.restriction
    DROP CONSTRAINT restriction_side_check,
    ADD COLUMN amount bigint CHECK (amount > 0),
    ADD COLUMN collected bigint CHECK (collected >= 0),
    ADD CONSTRAINT restriction_side_check
        CHECK (side IN ('outgoing', 'incoming', 'both', 'amount')),
    ADD CONSTRAINT restriction_amount CHECK ((side = 'amount') = (amount IS NOT NULL)
        AND (amount IS NULL) = (collected IS NULL)),
    -- Never more than was ordered, whoever collects.
    ADD CONSTRAINT restriction_collected CHECK (collected <= amount);

ALTER TABLE wallet.hold
    DROP CONSTRAINT hold_reason_code_check,
    ADD COLUMN restriction_id uuid REFERENCES wallet.restriction (id),
    ADD CONSTRAINT hold_reason_code_check
        CHECK (reason_code IN ('payment', 'card', 'order', 'review', 'closing')),
    ADD CONSTRAINT hold_of_order CHECK ((reason_code = 'order') = (restriction_id IS NOT NULL));
CREATE INDEX hold_by_restriction ON wallet.hold (restriction_id) WHERE restriction_id IS NOT NULL;

ALTER TABLE wallet.holder ADD COLUMN asked_at timestamptz NOT NULL DEFAULT clock_timestamp();

CREATE TABLE wallet.request (
    caller text NOT NULL,
    operation text NOT NULL,
    key uuid NOT NULL,
    content text NOT NULL,
    answer text NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('wallet.request', 'history');

CREATE FUNCTION wallet.take_key(p_caller text, p_operation text, p_key uuid, p_content text,
    OUT outcome text, OUT first_answer text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found wallet.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7361, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM wallet.request AS r
        WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE WHEN found.key IS NULL THEN 'new'
        WHEN found.content = p_content THEN 'same' ELSE 'key_reused' END;
    first_answer := CASE outcome WHEN 'same' THEN found.answer END;
END;
$$;

CREATE FUNCTION wallet.keep_answer(p_caller text, p_operation text, p_key uuid, p_content text,
    p_answer text) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO wallet.request (caller, operation, key, content, answer)
    VALUES (p_caller, p_operation, p_key, p_content, p_answer);
$$;

-- Runs after the ledger has booked and locked the balances, so of two bookings at once the
-- second sees the first. It ends the transaction with an error, so nothing of it can be kept.
-- The name of the rule carries what could have been used.
CREATE FUNCTION wallet.check_minimum(p_accounts uuid[], p_paid bigint[], p_minima bigint[])
RETURNS void LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    one record;
    free bigint;
BEGIN
    FOR one IN SELECT * FROM unnest(p_accounts, p_paid, p_minima) AS u(account, paid, smallest)
    LOOP
        SELECT n.available INTO free FROM ledger.balance_now(one.account) AS n;
        IF free < one.smallest THEN
            RAISE EXCEPTION 'below the smallest balance' USING ERRCODE = 'check_violation',
                CONSTRAINT = 'wallet_minimum.' || greatest(free + one.paid - one.smallest, 0);
        END IF;
    END LOOP;
END;
$$;

DROP FUNCTION wallet.restrict(uuid, uuid, text, text, text, text, text, timestamptz, date, text,
    integer);
-- Outcomes: done, not_found, review (WAL-030, WAL-033, WAL-034).
CREATE FUNCTION wallet.restrict(
    p_id uuid, p_wallet uuid, p_source text, p_side text, p_code text, p_class text,
    p_order text, p_ends timestamptz, p_review date, p_by text, p_review_days integer,
    p_amount bigint)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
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
            order_ref, starts_at, ends_at, review_on, set_by, amount, collected)
        VALUES (p_id, p_wallet, p_source, p_side, p_code, p_class, p_order, clock_timestamp(),
            p_ends, p_review, p_by, p_amount, CASE WHEN p_amount IS NOT NULL THEN 0 END);
    UPDATE wallet.wallet SET etag = etag + 1 WHERE id = p_wallet;
    RETURN 'done';
END;
$$;

-- The amounts that are still to be collected, oldest order first. The rows stay locked, so two
-- collections never count the same remainder.
CREATE FUNCTION wallet.due(p_wallet uuid)
RETURNS TABLE (restriction_id uuid, remaining bigint, collected bigint, ends_ms bigint)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT r.id, r.amount - r.collected, r.collected,
        (extract(epoch FROM r.ends_at) * 1000)::bigint
    FROM wallet.restriction AS r
    WHERE r.wallet_id = p_wallet AND r.state = 'active' AND r.side = 'amount'
        AND r.collected < r.amount AND (r.ends_at IS NULL OR r.ends_at > clock_timestamp())
    ORDER BY r.starts_at, r.id FOR UPDATE;
$$;

CREATE FUNCTION wallet.note_collected(p_restriction uuid, p_hold uuid, p_amount bigint)
RETURNS void LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE wallet.restriction SET collected = collected + p_amount WHERE id = p_restriction;
    INSERT INTO wallet.hold (hold_id, wallet_id, reason_code, restriction_id)
        SELECT p_hold, r.wallet_id, 'order', r.id FROM wallet.restriction AS r
        WHERE r.id = p_restriction;
$$;

-- The holds of an order that the ledger still counts.
CREATE FUNCTION wallet.order_holds(p_restriction uuid) RETURNS TABLE (hold_id uuid)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT h.id FROM wallet.hold AS w JOIN ledger.hold AS h ON h.id = w.hold_id
    WHERE w.restriction_id = p_restriction AND h.state = 'active' ORDER BY h.id;
$$;

-- Balance and active holds of a wallet from one snapshot (WAL-021): one row for each hold, and
-- one with an empty hold where there is none. The currency is that of the wallet.
CREATE FUNCTION wallet.state_of(p_wallet uuid)
RETURNS TABLE (currency text, booked bigint, held bigint, available bigint, hold_id uuid,
    amount bigint, reason_code text, expires_ms bigint)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT x.currency, n.booked, n.held, n.available, o.id, o.left_over, o.reason_code, o.ends
    FROM wallet.wallet AS x
    CROSS JOIN LATERAL ledger.balance_now(x.account_id) AS n
    LEFT JOIN LATERAL (
        SELECT h.id, h.amount - h.captured - h.released AS left_over, w.reason_code,
            (extract(epoch FROM h.expires_at) * 1000)::bigint AS ends
        FROM wallet.hold AS w JOIN ledger.hold AS h ON h.id = w.hold_id
        WHERE w.wallet_id = x.id AND h.state = 'active'
    ) AS o ON true
    WHERE x.id = p_wallet ORDER BY o.id LIMIT 1000;
$$;

-- As before, and also for a person who is added to a joint wallet that is already in use.
CREATE OR REPLACE FUNCTION wallet.answer(p_wallet uuid, p_party text, p_accept boolean,
    p_max_age interval)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    w wallet.wallet%ROWTYPE;
BEGIN
    SELECT x.* INTO w FROM wallet.wallet AS x WHERE x.id = p_wallet FOR UPDATE;
    IF NOT FOUND OR w.state = 'closed'
        OR (w.state = 'pending' AND w.opened_at + p_max_age <= clock_timestamp())
    THEN
        RETURN 'not_found';
    END IF;
    UPDATE wallet.holder SET state = CASE WHEN p_accept THEN 'active' ELSE 'declined' END,
            accepted_at = CASE WHEN p_accept THEN clock_timestamp() END
        WHERE wallet_id = p_wallet AND party_id = p_party AND state = 'asked'
            AND (w.state = 'pending' OR asked_at + p_max_age > clock_timestamp());
    IF NOT FOUND THEN
        RETURN 'not_found';
    END IF;
    IF w.state = 'active' THEN
        UPDATE wallet.wallet SET etag = etag + 1 WHERE id = p_wallet;
        RETURN 'joined';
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

-- Outcomes: done, not_found, changed, approval, holders (WAL-042). A list of holders, if one is
-- given, is the whole list beside the owner. Adding a person, ending the right of another and
-- lowering `all` need every holder; raising to `all` and leaving need the person alone.
CREATE FUNCTION wallet.set_holders(p_wallet uuid, p_party text, p_etag bigint, p_parties text[],
    p_relations text[], p_signing text, p_approvers text[])
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    w wallet.wallet%ROWTYPE;
    agreed boolean;
    listed boolean := cardinality(p_parties) > 0;
BEGIN
    SELECT x.* INTO w FROM wallet.wallet AS x WHERE x.id = p_wallet AND x.state = 'active'
        AND EXISTS (SELECT FROM wallet.holder AS h WHERE h.wallet_id = x.id
            AND h.party_id = p_party AND h.state = 'active'
            AND h.holder_right IN ('owner', 'joint_holder')) FOR UPDATE;
    IF NOT FOUND THEN
        RETURN 'not_found';
    END IF;
    IF w.etag <> p_etag THEN
        RETURN 'changed';
    END IF;
    agreed := NOT EXISTS (SELECT FROM wallet.holder AS h WHERE h.wallet_id = p_wallet
        AND h.state = 'active' AND h.holder_right IN ('owner', 'joint_holder')
        AND h.party_id <> ALL (p_approvers));
    IF w.signing = 'all' AND p_signing <> 'all' AND NOT agreed THEN
        RETURN 'approval';
    END IF;
    IF w.purpose <> 'joint' OR p_signing = 'single' THEN
        RETURN 'holders';
    END IF;
    IF listed THEN
        IF w.owner_ref = ANY (p_parties) OR cardinality(p_parties)
            <> (SELECT count(DISTINCT u) FROM unnest(p_parties) AS u)
        THEN
            RETURN 'holders';
        END IF;
        IF NOT agreed AND (EXISTS (SELECT FROM unnest(p_parties) AS u(party)
                WHERE NOT EXISTS (SELECT FROM wallet.holder AS h WHERE h.wallet_id = p_wallet
                    AND h.party_id = u.party AND h.state IN ('active', 'asked')))
            OR EXISTS (SELECT FROM wallet.holder AS h WHERE h.wallet_id = p_wallet
                AND h.state = 'active' AND h.holder_right = 'joint_holder'
                AND h.party_id <> p_party AND h.party_id <> ALL (p_parties)))
        THEN
            RETURN 'approval';
        END IF;
        UPDATE wallet.holder AS h SET state = 'ended', ended_at = clock_timestamp()
            WHERE h.wallet_id = p_wallet AND h.holder_right = 'joint_holder'
                AND h.state IN ('active', 'asked') AND h.party_id <> ALL (p_parties);
        INSERT INTO wallet.holder AS h (wallet_id, party_id, holder_right, relation_id, state)
            SELECT p_wallet, u.party, 'joint_holder', u.relation, 'asked'
            FROM unnest(p_parties, p_relations) AS u(party, relation)
        ON CONFLICT (wallet_id, party_id) DO UPDATE SET state = 'asked',
            relation_id = excluded.relation_id, asked_at = clock_timestamp(),
            accepted_at = NULL, ended_at = NULL
        WHERE h.state IN ('ended', 'declined');
    END IF;
    UPDATE wallet.wallet SET signing = p_signing, etag = etag + 1 WHERE id = p_wallet;
    RETURN 'done';
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON wallet.request FROM wallet_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA wallet FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    wallet.take_key(text, text, uuid, text), wallet.keep_answer(text, text, uuid, text, text),
    wallet.check_minimum(uuid[], bigint[], bigint[]),
    wallet.restrict(uuid, uuid, text, text, text, text, text, timestamptz, date, text, integer,
        bigint),
    wallet.due(uuid), wallet.note_collected(uuid, uuid, bigint), wallet.order_holds(uuid),
    wallet.set_holders(uuid, text, bigint, text[], text[], text, text[])
    TO wallet_write;
GRANT EXECUTE ON FUNCTION wallet.state_of(uuid) TO wallet_write, wallet_read;

-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Unused wallets (WAL-060 to WAL-063). Only an act of the owner keeps a wallet awake. A dormant
-- wallet sends nothing and receives as before; nothing here moves or charges money.

CREATE TABLE wallet.activity (
    wallet_id uuid PRIMARY KEY REFERENCES wallet.wallet (id),
    acted_on date NOT NULL,
    dormant_on date,
    cause_id uuid NOT NULL
);
CREATE INDEX activity_awake ON wallet.activity (acted_on, wallet_id) WHERE dormant_on IS NULL;
SELECT kit.keep('wallet.activity', 'state');

-- Each notice once for the act after which it counts.
CREATE TABLE wallet.dormancy_notice (
    wallet_id uuid NOT NULL REFERENCES wallet.wallet (id),
    since date NOT NULL,
    days_before integer NOT NULL CHECK (days_before BETWEEN 1 AND 180),
    cause_id uuid NOT NULL,
    PRIMARY KEY (wallet_id, since, days_before)
);
SELECT kit.keep('wallet.dormancy_notice', 'history');

INSERT INTO wallet.activity (wallet_id, acted_on) SELECT w.id, current_date FROM wallet.wallet AS w;

CREATE FUNCTION wallet.begin_activity() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO wallet.activity (wallet_id, acted_on) VALUES (NEW.id, current_date);
    RETURN NULL;
END;
$$;
CREATE TRIGGER wallet_begin_activity AFTER INSERT ON wallet.wallet
    FOR EACH ROW EXECUTE FUNCTION wallet.begin_activity();
ALTER TABLE wallet.wallet ENABLE ALWAYS TRIGGER wallet_begin_activity;

-- As before, and: nothing leaves a dormant wallet, and a confirmation of the owner or of a
-- holder counts as activity, at most once a day. Where a wallet has no holder, any confirmation
-- that the caller has checked counts.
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
        IF p_holders AND one.outs AND cardinality(p_approvers) > 0 AND (
            EXISTS (SELECT FROM wallet.holder AS h WHERE h.wallet_id = w.id AND h.state = 'active'
                AND h.holder_right IN ('owner', 'joint_holder')
                AND h.party_id = ANY (p_approvers))
            OR NOT EXISTS (SELECT FROM wallet.holder AS h WHERE h.wallet_id = w.id))
        THEN
            UPDATE wallet.activity AS a SET acted_on = current_date
                WHERE a.wallet_id = w.id AND a.acted_on < current_date;
        END IF;
    END LOOP;
    outcome := 'done';
    reason_class := NULL;
END;
$$;

-- Sets dormant what nobody has used for this long, the longest unused first (WAL-062). The
-- wallets are locked before they are looked at again, so a payment comes wholly before or after.
CREATE FUNCTION wallet.sweep_dormant(p_months integer, p_most integer)
RETURNS TABLE (wallet_id uuid, owner_ref text, dormant_on text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    until date := (current_date - make_interval(months => p_months))::date;
    picked uuid[];
BEGIN
    IF p_months < 3 OR p_months > 36 THEN
        RAISE EXCEPTION 'outside the range' USING ERRCODE = 'check_violation';
    END IF;
    picked := ARRAY(SELECT a.wallet_id FROM wallet.activity AS a
        JOIN wallet.wallet AS w ON w.id = a.wallet_id
        WHERE a.dormant_on IS NULL AND a.acted_on <= until AND w.state = 'active'
        ORDER BY a.acted_on, a.wallet_id LIMIT p_most);
    PERFORM FROM wallet.wallet AS w WHERE w.id = ANY (picked) ORDER BY w.id FOR UPDATE;
    RETURN QUERY
    WITH done AS (
        UPDATE wallet.activity AS a SET dormant_on = current_date FROM wallet.wallet AS w
            WHERE a.wallet_id = ANY (picked) AND w.id = a.wallet_id AND w.state = 'active'
                AND a.dormant_on IS NULL AND a.acted_on <= until
            RETURNING a.wallet_id, w.owner_ref, a.dormant_on
    ), stamped AS (
        UPDATE wallet.wallet AS w SET etag = w.etag + 1 FROM done AS d WHERE w.id = d.wallet_id
    )
    SELECT d.wallet_id, d.owner_ref, d.dormant_on::text FROM done AS d ORDER BY d.wallet_id;
END;
$$;

-- Notes each notice whose time has come and names each such wallet once (WAL-061).
CREATE FUNCTION wallet.notice_dormancy(p_months integer, p_days integer[], p_most integer)
RETURNS TABLE (wallet_id uuid, owner_ref text, dormant_on text)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH near AS (
        SELECT a.wallet_id, w.owner_ref, a.acted_on AS since,
            (a.acted_on + make_interval(months => p_months))::date AS due
        FROM wallet.activity AS a JOIN wallet.wallet AS w ON w.id = a.wallet_id
        WHERE a.dormant_on IS NULL AND w.state = 'active'
            AND a.acted_on > (current_date - make_interval(months => p_months))::date
            AND a.acted_on <= (current_date - make_interval(months => p_months))::date
                + (SELECT max(d) FROM unnest(p_days) AS d)
    ), owed AS (
        SELECT n.wallet_id, n.owner_ref, n.since, n.due, d.days FROM near AS n
        CROSS JOIN unnest(p_days) AS d(days)
        WHERE n.due - current_date <= d.days AND NOT EXISTS (SELECT FROM wallet.dormancy_notice AS s
            WHERE s.wallet_id = n.wallet_id AND s.since = n.since AND s.days_before = d.days)
        ORDER BY n.due, n.wallet_id LIMIT p_most
    ), noted AS (
        INSERT INTO wallet.dormancy_notice (wallet_id, since, days_before)
            SELECT o.wallet_id, o.since, o.days FROM owed AS o
            ON CONFLICT DO NOTHING RETURNING wallet_id
    )
    SELECT DISTINCT o.wallet_id, o.owner_ref, o.due::text FROM owed AS o
        JOIN noted AS n ON n.wallet_id = o.wallet_id ORDER BY o.wallet_id;
$$;

-- Wakes a dormant wallet of this owner. Outcomes: done, not_found (WAL-063).
CREATE FUNCTION wallet.reactivate(p_wallet uuid, p_party text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM wallet.wallet AS w WHERE w.id = p_wallet AND w.owner_ref = p_party
        AND w.state = 'active' AND NOT EXISTS (SELECT FROM wallet.gone AS g
            WHERE g.party_id = p_party) FOR UPDATE;
    IF NOT FOUND THEN
        RETURN 'not_found';
    END IF;
    UPDATE wallet.activity SET dormant_on = NULL, acted_on = current_date
        WHERE wallet_id = p_wallet AND dormant_on IS NOT NULL;
    IF FOUND THEN
        UPDATE wallet.wallet SET etag = etag + 1 WHERE id = p_wallet;
    END IF;
    RETURN 'done';
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON wallet.activity, wallet.dormancy_notice FROM wallet_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA wallet FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    wallet.sweep_dormant(integer, integer), wallet.notice_dormancy(integer, integer[], integer),
    wallet.reactivate(uuid, text)
    TO wallet_write;

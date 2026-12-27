-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Reversals by the institution (MOV-042, MOV-044) and the wallet of a merchant.

CREATE TABLE movement.reversal (
    movement_id uuid PRIMARY KEY,
    quote_id uuid NOT NULL UNIQUE,
    original_id uuid NOT NULL REFERENCES movement.movement (id),
    -- A new journal for what goes back; else the mirror of the whole journal.
    part boolean NOT NULL,
    staff text NOT NULL,
    second_staff text NOT NULL,
    reason_code text NOT NULL,
    cause_id uuid NOT NULL,
    CONSTRAINT reversal_two_staff CHECK (staff <> second_staff)
);
SELECT kit.keep('movement.reversal', 'history');
CREATE INDEX reversal_original ON movement.reversal (original_id);

-- What the fee rule of a quote gives back (PRL-006). No row: not known.
CREATE TABLE movement.quote_give_back (
    quote_id uuid PRIMARY KEY REFERENCES movement.quote (id),
    rule text NOT NULL CHECK (rule IN ('full', 'proportion', 'none')),
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.quote_give_back', 'history');

-- What has gone back, what the receiver has, and the fee rule.
CREATE FUNCTION movement.reversal_state(p_id uuid, OUT given bigint, OUT funds bigint,
    OUT rule text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce((SELECT g.given FROM movement.given_back AS g WHERE g.original_id = m.id), 0),
        coalesce((SELECT greatest(b.available, 0) FROM ledger.journal AS j
            JOIN ledger.line AS l ON l.journal_id = j.id AND l.side = 'credit'
            JOIN ledger.account AS a ON a.id = l.account_id AND a.code NOT IN ('4000', '2500')
            CROSS JOIN LATERAL ledger.balance_now(a.id) AS b
            WHERE j.movement_id = m.id LIMIT 1), 0),
        coalesce((SELECT q.rule FROM movement.quote_give_back AS q
            WHERE q.quote_id = m.quote_id), 'none')
    FROM movement.movement AS m WHERE m.id = p_id
$$;

-- The one journal of a completed movement that staff may reverse; nothing for any other.
-- A movement with charges is not one: the fee rule that says what is given back cannot be read.
-- A reversal pays back charges with the part: the payer gets more than the receiver gives.
ALTER TABLE movement.quote DROP CONSTRAINT quote_sums, ADD CONSTRAINT quote_sums CHECK (
    CASE movement_type
        WHEN 'reversal' THEN total = amount AND received >= amount AND fee = 0 AND tax = 0
        ELSE (total >= amount AND amount >= received
        AND total - received = fee + tax)
    END);

CREATE FUNCTION movement.reversible(p_id uuid) RETURNS uuid
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT (array_agg(j.id))[1] FROM movement.movement AS m
        JOIN ledger.journal AS j ON j.movement_id = m.id
    WHERE m.id = p_id AND m.state = 'completed'
        AND (m.fee + m.tax = 0 OR EXISTS (SELECT FROM movement.quote_give_back AS g
            WHERE g.quote_id = m.quote_id))
        AND m.movement_type IN ('own_transfer', 'p2p_transfer', 'merchant_payment')
    HAVING count(*) = 1
$$;

-- Stores the reversal with its quote and its movement, as received. The caller books the mirror
-- and ends the movement in the same transaction.
CREATE FUNCTION movement.put_reversal(
    p_id uuid, p_reference text, p_original uuid, p_principal text, p_key uuid,
    p_staff text, p_second text, p_reason text, p_now bigint, p_amount bigint, p_back bigint)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    o movement.movement%ROWTYPE;
    v_hash bytea := sha256(convert_to(p_original || ' ' || p_reason, 'UTF8'));
    v_part boolean;
BEGIN
    SELECT * INTO o FROM movement.movement WHERE id = p_original FOR UPDATE;
    IF NOT FOUND OR movement.reversible(p_original) IS NULL OR p_amount <= 0
        OR p_back NOT BETWEEN 0 AND o.fee + o.tax THEN
        RETURN false;
    END IF;
    v_part := (p_amount, p_back, (SELECT s.given FROM movement.reversal_state(o.id) AS s))
        IS DISTINCT FROM (o.received, o.fee + o.tax, 0::bigint);
    INSERT INTO movement.reversal (movement_id, quote_id, original_id, staff, second_staff,
        reason_code, part)
    VALUES (p_id, p_id, p_original, p_staff, p_second, p_reason, v_part);
    INSERT INTO movement.quote (id, movement_type, definition_version, party, session_id,
        device, channel, source, destination, destination_party, currency, amount, received,
        total, fee, tax, charge_codes, charge_amounts, charge_payers, approval_level,
        content_hash, created_ms, expires_ms)
    VALUES (p_id, 'reversal', 1, o.destination_party, p_id, 'staff', 'system', o.destination,
        o.source, o.party, o.currency, p_amount, p_amount + p_back, p_amount, 0, 0, '{}', '{}',
        '{}', 'approve', v_hash, p_now, p_now + 1);
    INSERT INTO movement.movement (id, reference, movement_type, definition_version, state,
        principal, idempotency_key, request_hash, quote_id, party, device, channel, source,
        destination, destination_party, currency, amount, received, total, fee, tax,
        charge_codes, charge_amounts, charge_payers, approval_id, approval_hash, created_ms)
    VALUES (p_id, p_reference, 'reversal', 1, 'received', p_principal, p_key, v_hash, p_id,
        o.destination_party, 'staff', 'system', o.destination, o.source, o.party, o.currency,
        p_amount, p_amount + p_back, p_amount, 0, 0, '{}', '{}', '{}', p_id, v_hash, p_now);
    RETURN true;
END;
$$;

-- Holds for every writer: a reversal mirrors a reversible movement whole, has two staff, and
-- counts in the one sum of what is given back (MOV-044).
CREATE FUNCTION movement.count_reversal() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    o movement.movement%ROWTYPE;
    v_part boolean;
    v_given bigint;
    v_rule text;
    v_back bigint := NEW.received - NEW.amount;
BEGIN
    SELECT v.part INTO v_part FROM movement.reversal AS v
        WHERE v.movement_id = NEW.id AND v.quote_id = NEW.quote_id;
    SELECT m.* INTO o FROM movement.reversal AS v
        JOIN movement.movement AS m ON m.id = v.original_id
        WHERE v.movement_id = NEW.id AND v.quote_id = NEW.quote_id FOR UPDATE OF m;
    IF NOT FOUND OR movement.reversible(o.id) IS NULL THEN
        RAISE EXCEPTION 'not the mirror of a movement' USING ERRCODE = 'check_violation';
    END IF;
    SELECT s.given, s.rule INTO v_given, v_rule FROM movement.reversal_state(o.id) AS s;
    IF (NEW.source, NEW.destination, NEW.currency, NEW.party, NEW.destination_party,
            NEW.total, NEW.fee, NEW.tax)
            IS DISTINCT FROM (o.destination, o.source, o.currency, o.destination_party,
                o.party, NEW.amount, 0::bigint, 0::bigint)
        OR v_back NOT BETWEEN 0 AND o.fee + o.tax
        OR (v_rule = 'none' AND v_back <> 0)
        OR (v_rule = 'full'
            AND v_back <> CASE WHEN v_given = 0 THEN o.fee + o.tax ELSE 0 END)
        -- Fee and tax are each rounded once.
        OR (v_rule = 'proportion' AND abs(v_back::numeric * o.received
            - (o.fee + o.tax)::numeric * NEW.amount) >= 2 * o.received::numeric)
        OR (NOT v_part AND (v_given <> 0
            OR (NEW.amount, NEW.received) IS DISTINCT FROM (o.received, o.total))) THEN
        RAISE EXCEPTION 'not the mirror of a movement' USING ERRCODE = 'check_violation';
    END IF;
    INSERT INTO movement.given_back (original_id, currency, got)
        VALUES (o.id, o.currency, o.received) ON CONFLICT DO NOTHING;
    UPDATE movement.given_back SET given = given + NEW.amount WHERE original_id = o.id;
    RETURN NEW;
END;
$$;
CREATE TRIGGER b_count_reversal BEFORE INSERT ON movement.movement
    FOR EACH ROW WHEN (NEW.movement_type = 'reversal')
    EXECUTE FUNCTION movement.count_reversal();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER b_count_reversal;

-- At the end of its transaction a reversal is completed and its original is mirrored.
CREATE FUNCTION movement.guard_reversed() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v movement.reversal%ROWTYPE;
    booked boolean;
BEGIN
    SELECT r.* INTO v FROM movement.reversal AS r
        JOIN movement.movement AS m ON m.id = r.movement_id
        WHERE r.movement_id = NEW.id AND m.state = 'completed';
    IF NOT FOUND THEN
        RAISE EXCEPTION 'a reversal without its booking' USING ERRCODE = 'check_violation';
    END IF;
    IF NOT v.part THEN
        booked := EXISTS (SELECT FROM ledger.journal AS j
            JOIN ledger.journal_key AS k ON k.reverses = j.id
            WHERE j.movement_id = v.original_id AND j.reverses IS NULL);
    ELSE
        -- One journal of its own: the payer gets `received`, the receiver gives `amount`,
        -- and all parts together take no account above what the original booked on it.
        booked := (SELECT count(*) = 1 AND bool_and(j.reverses IS NULL)
                FROM ledger.journal AS j WHERE j.movement_id = NEW.id)
            AND (SELECT sum(l.amount) FILTER (WHERE l.side = 'credit') = NEW.received
                    AND sum(l.amount) FILTER (WHERE l.side = 'debit'
                        AND a.code NOT IN ('4000', '2500')) = NEW.amount
                FROM ledger.journal AS j JOIN ledger.line AS l ON l.journal_id = j.id
                JOIN ledger.account AS a ON a.id = l.account_id
                WHERE j.movement_id = NEW.id)
            AND NOT EXISTS (SELECT FROM movement.reversal AS r
                JOIN ledger.journal AS j ON j.movement_id = r.movement_id
                JOIN ledger.line AS l ON l.journal_id = j.id
                WHERE r.original_id = v.original_id AND r.part
                GROUP BY l.account_id, l.side
                HAVING sum(l.amount) > coalesce((SELECT sum(x.amount)
                    FROM ledger.journal AS oj JOIN ledger.line AS x ON x.journal_id = oj.id
                    WHERE oj.movement_id = v.original_id AND x.account_id = l.account_id
                        AND x.side <> l.side), 0));
    END IF;
    IF booked IS NOT TRUE THEN
        RAISE EXCEPTION 'a reversal without its booking' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NULL;
END;
$$;
CREATE CONSTRAINT TRIGGER c_reversed AFTER INSERT ON movement.movement
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (NEW.movement_type = 'reversal')
    EXECUTE FUNCTION movement.guard_reversed();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER c_reversed;

-- A reversal has two staff in place of a confirmer, as money received has none.
CREATE OR REPLACE FUNCTION movement.guard_ended() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state = 'authorised' AND OLD.state <> 'authorised'
        AND NOT EXISTS (SELECT FROM movement.incoming AS i WHERE i.movement_id = NEW.id)
        AND NEW.movement_type <> 'reversal'
        AND movement.ended_of(NEW.id) IS NOT NULL
    THEN
        RAISE EXCEPTION 'a confirmer has ended, or it is not known'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

-- Whether this wallet is a merchant wallet by the word of `wallets`.
CREATE FUNCTION movement.merchant_wallet(p_wallet uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT FROM wallet.wallet WHERE id = p_wallet AND kind = 'merchant')
$$;

CREATE FUNCTION movement.guard_merchant_wallet() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM movement.quote AS q WHERE q.id = NEW.quote_id
            AND movement.merchant_wallet(CASE q.movement_type
                WHEN 'refund' THEN q.source ELSE q.destination END)) THEN
        RAISE EXCEPTION 'not a merchant wallet' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER a_merchant_wallet BEFORE INSERT ON movement.shop_quote
    FOR EACH ROW EXECUTE FUNCTION movement.guard_merchant_wallet();

-- What the unsettled account `2210` of a merchant holds; nothing below zero.
CREATE FUNCTION movement.unsettled_of(p_merchant text, p_currency text) RETURNS bigint
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT greatest(coalesce((SELECT b.available FROM ledger.account AS a
        CROSS JOIN LATERAL ledger.balance_now(a.id) AS b
        WHERE a.code = '2210' AND a.owner_ref = p_merchant AND a.currency = p_currency
            AND a.status <> 'closed'), 0), 0)
$$;

REVOKE INSERT, UPDATE, DELETE ON movement.reversal FROM movement_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;
GRANT EXECUTE ON FUNCTION movement.reversible(uuid), movement.reversal_state(uuid), movement.merchant_wallet(uuid),
    movement.unsettled_of(text, text),
    movement.put_reversal(uuid, text, uuid, text, uuid, text, text, text, bigint, bigint,
        bigint)
    TO movement_write;

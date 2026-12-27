-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Reversals by the institution (MOV-042, MOV-044) and the wallet of a merchant.

CREATE TABLE movement.reversal (
    movement_id uuid PRIMARY KEY,
    quote_id uuid NOT NULL UNIQUE,
    original_id uuid NOT NULL UNIQUE REFERENCES movement.movement (id),
    staff text NOT NULL,
    second_staff text NOT NULL,
    reason_code text NOT NULL,
    cause_id uuid NOT NULL,
    CONSTRAINT reversal_two_staff CHECK (staff <> second_staff)
);
SELECT kit.keep('movement.reversal', 'history');

-- The one journal of a completed movement that staff may reverse; nothing for any other.
-- A movement with charges is not one: the fee rule that says what is given back cannot be read.
CREATE FUNCTION movement.reversible(p_id uuid) RETURNS uuid
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT (array_agg(j.id))[1] FROM movement.movement AS m
        JOIN ledger.journal AS j ON j.movement_id = m.id
    WHERE m.id = p_id AND m.state = 'completed' AND m.fee = 0 AND m.tax = 0
        AND m.received = m.amount
        AND m.movement_type IN ('own_transfer', 'p2p_transfer', 'merchant_payment')
    HAVING count(*) = 1
$$;

-- Stores the reversal with its quote and its movement, as received. The caller books the mirror
-- and ends the movement in the same transaction.
CREATE FUNCTION movement.put_reversal(
    p_id uuid, p_reference text, p_original uuid, p_principal text, p_key uuid,
    p_staff text, p_second text, p_reason text, p_now bigint)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    o movement.movement%ROWTYPE;
    v_hash bytea := sha256(convert_to(p_original || ' ' || p_reason, 'UTF8'));
BEGIN
    SELECT * INTO o FROM movement.movement WHERE id = p_original FOR UPDATE;
    IF NOT FOUND OR movement.reversible(p_original) IS NULL THEN
        RETURN false;
    END IF;
    INSERT INTO movement.reversal (movement_id, quote_id, original_id, staff, second_staff,
        reason_code)
    VALUES (p_id, p_id, p_original, p_staff, p_second, p_reason);
    INSERT INTO movement.quote (id, movement_type, definition_version, party, session_id,
        device, channel, source, destination, destination_party, currency, amount, received,
        total, fee, tax, charge_codes, charge_amounts, charge_payers, approval_level,
        content_hash, created_ms, expires_ms)
    VALUES (p_id, 'reversal', 1, o.destination_party, p_id, 'staff', 'system', o.destination,
        o.source, o.party, o.currency, o.received, o.received, o.received, 0, 0, '{}', '{}',
        '{}', 'approve', v_hash, p_now, p_now + 1);
    INSERT INTO movement.movement (id, reference, movement_type, definition_version, state,
        principal, idempotency_key, request_hash, quote_id, party, device, channel, source,
        destination, destination_party, currency, amount, received, total, fee, tax,
        charge_codes, charge_amounts, charge_payers, approval_id, approval_hash, created_ms)
    VALUES (p_id, p_reference, 'reversal', 1, 'received', p_principal, p_key, v_hash, p_id,
        o.destination_party, 'staff', 'system', o.destination, o.source, o.party, o.currency,
        o.received, o.received, o.received, 0, 0, '{}', '{}', '{}', p_id, v_hash, p_now);
    RETURN true;
END;
$$;

-- Holds for every writer: a reversal mirrors a reversible movement whole, has two staff, and
-- counts in the one sum of what is given back (MOV-044).
CREATE FUNCTION movement.count_reversal() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    o movement.movement%ROWTYPE;
BEGIN
    SELECT m.* INTO o FROM movement.reversal AS v
        JOIN movement.movement AS m ON m.id = v.original_id
        WHERE v.movement_id = NEW.id AND v.quote_id = NEW.quote_id;
    IF NOT FOUND OR movement.reversible(o.id) IS NULL
        OR (NEW.source, NEW.destination, NEW.currency, NEW.amount, NEW.party,
                NEW.destination_party)
            IS DISTINCT FROM (o.destination, o.source, o.currency, o.received,
                o.destination_party, o.party) THEN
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
BEGIN
    IF NOT EXISTS (SELECT FROM movement.movement AS m
            JOIN movement.reversal AS v ON v.movement_id = m.id
            JOIN ledger.journal AS j ON j.movement_id = v.original_id AND j.reverses IS NULL
            JOIN ledger.journal_key AS k ON k.reverses = j.id
            WHERE m.id = NEW.id AND m.state = 'completed') THEN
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
GRANT EXECUTE ON FUNCTION movement.reversible(uuid), movement.merchant_wallet(uuid),
    movement.unsettled_of(text, text),
    movement.put_reversal(uuid, text, uuid, text, uuid, text, text, text, bigint)
    TO movement_write;

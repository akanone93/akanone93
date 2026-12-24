-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The ledger: holds (LED-030 to LED-037). A hold is changed only while the balance of its
-- account is locked, so captures, releases and the expiry of one account follow each other.

CREATE TABLE ledger.hold (
    id uuid PRIMARY KEY,
    account_id uuid NOT NULL REFERENCES ledger.balance (account_id),
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    captured bigint NOT NULL DEFAULT 0 CHECK (captured >= 0),
    released bigint NOT NULL DEFAULT 0 CHECK (released >= 0),
    state text NOT NULL DEFAULT 'active'
        CHECK (state IN ('active', 'captured', 'released', 'expired')),
    movement_id uuid NOT NULL,
    placed_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    placed_by text NOT NULL CHECK (placed_by ~ '^[a-z][a-z_-]{0,39}$'),
    expires_at timestamptz NOT NULL,
    ending text NOT NULL CHECK (ending IN ('time', 'decision')),
    -- The expiry time for which holdOverdue was sent.
    overdue_for timestamptz,
    cause_id uuid NOT NULL,
    CONSTRAINT hold_not_exceeded CHECK (captured + released <= amount),
    CONSTRAINT hold_state_fits CHECK (CASE state
        WHEN 'active' THEN captured + released < amount
        WHEN 'released' THEN captured = 0 AND released = amount
        WHEN 'captured' THEN captured > 0 AND captured + released = amount
        ELSE ending = 'time' AND released > 0 AND captured + released = amount END)
) WITH (fillfactor = 80);
COMMENT ON TABLE ledger.hold IS 'Reserved amounts.';
CREATE INDEX hold_by_account ON ledger.hold (account_id) WHERE state = 'active';
CREATE INDEX hold_due ON ledger.hold (expires_at)
    WHERE state = 'active' AND (ending = 'time' OR overdue_for IS DISTINCT FROM expires_at);
SELECT kit.keep('ledger.hold', 'state');

-- Every change of a hold with its result, so that a repeat with the same key finds it.
CREATE TABLE ledger.hold_change (
    hold_id uuid NOT NULL,
    change_no bigint GENERATED ALWAYS AS IDENTITY,
    kind text NOT NULL
        CHECK (kind IN ('placed', 'captured', 'released', 'extended', 'expired', 'overdue')),
    -- The key of the intention. A capture has that of its journal.
    change_key text CONSTRAINT hold_change_once UNIQUE
        CHECK (change_key ~ '^[A-Za-z0-9_.:/+-]{1,100}$'),
    journal_id uuid,
    -- What the change asked for: an amount, or nothing for the whole rest.
    asked bigint,
    -- Whether a capture also gave back the rest.
    asked_rest boolean NOT NULL DEFAULT false,
    captured bigint NOT NULL,
    released bigint NOT NULL,
    state text NOT NULL CHECK (state IN ('active', 'captured', 'released', 'expired')),
    expires_at timestamptz NOT NULL,
    -- The balance after the change.
    booked bigint NOT NULL,
    held bigint NOT NULL,
    available bigint NOT NULL,
    last_seq bigint NOT NULL,
    changed_at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (hold_id, change_no),
    CONSTRAINT hold_change_capture_has_journal CHECK ((kind = 'captured') = (journal_id IS NOT NULL))
);
COMMENT ON TABLE ledger.hold_change IS 'Every change of every hold.';
CREATE INDEX hold_change_by_journal ON ledger.hold_change (journal_id) WHERE journal_id IS NOT NULL;
SELECT kit.keep('ledger.hold_change', 'history');

CREATE FUNCTION ledger.check_hold_change() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.state <> 'active' OR NEW.captured < OLD.captured OR NEW.released < OLD.released
        OR (NEW.id, NEW.account_id, NEW.amount, NEW.currency, NEW.movement_id, NEW.placed_at,
            NEW.placed_by, NEW.ending)
        IS DISTINCT FROM (OLD.id, OLD.account_id, OLD.amount, OLD.currency, OLD.movement_id,
            OLD.placed_at, OLD.placed_by, OLD.ending) THEN
        RAISE EXCEPTION 'this change of a hold is not allowed'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'hold_order';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER hold_change BEFORE UPDATE ON ledger.hold
    FOR EACH ROW EXECUTE FUNCTION ledger.check_hold_change();
ALTER TABLE ledger.hold ENABLE ALWAYS TRIGGER hold_change;

-- The balance on the normal side, with the lines that wait for the roll-up. Those that raise it
-- count as booked and not as available; those that lower it count as both.
CREATE FUNCTION ledger.balance_now(
    p_account uuid, OUT booked bigint, OUT held bigint, OUT available bigint, OUT last_seq bigint
) LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT rolled.booked + waiting.raised - waiting.lowered, rolled.held,
        rolled.booked - waiting.lowered - rolled.held - coalesce(rolled.lowest, 0), rolled.last_seq
    FROM (
        SELECT b.normal_side, b.held, b.lowest, b.last_seq, CASE b.normal_side
            WHEN 'debit' THEN b.booked_debit - b.booked_credit
            ELSE b.booked_credit - b.booked_debit END AS booked
        FROM ledger.balance AS b WHERE b.account_id = p_account
    ) AS rolled CROSS JOIN LATERAL (
        SELECT coalesce(sum(p.amount) FILTER (WHERE p.side = rolled.normal_side), 0)::bigint
                AS raised,
            coalesce(sum(p.amount) FILTER (WHERE p.side <> rolled.normal_side), 0)::bigint
                AS lowered
        FROM ledger.pending_line AS p WHERE p.account_id = p_account
    ) AS waiting;
$$;

-- Whether a hold can still be used: a hold that ends by time ends at its moment, also when the
-- sweep has not come by yet (LED-034).
CREATE FUNCTION ledger.is_usable(p_state text, p_ending text, p_expires timestamptz)
RETURNS boolean
LANGUAGE sql VOLATILE SET search_path = pg_catalog, pg_temp AS $$
    SELECT p_state = 'active' AND (p_ending = 'decision' OR clock_timestamp() < p_expires);
$$;

CREATE FUNCTION ledger.change_held(p_account uuid, p_change bigint) RETURNS void
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE ledger.balance AS b SET held = b.held + p_change, version = b.version + 1
    WHERE b.account_id = p_account;
$$;

-- Writes one change of an active hold whose account is locked. The caller has changed the
-- balance before, so that the history shows the balance after the change.
CREATE FUNCTION ledger.change_hold(
    p_hold uuid, p_kind text, p_capture bigint, p_release bigint, p_expires timestamptz,
    p_key text, p_journal uuid, p_asked bigint, p_rest boolean
) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    changed ledger.hold;
BEGIN
    UPDATE ledger.hold AS h SET captured = h.captured + p_capture,
        released = h.released + p_release, expires_at = coalesce(p_expires, h.expires_at),
        overdue_for = CASE WHEN p_kind = 'overdue' THEN h.expires_at ELSE h.overdue_for END,
        state = CASE WHEN h.captured + h.released + p_capture + p_release < h.amount THEN 'active'
            WHEN p_kind = 'expired' THEN 'expired'
            WHEN h.captured + p_capture > 0 THEN 'captured' ELSE 'released' END
    WHERE h.id = p_hold RETURNING h.* INTO STRICT changed;
    PERFORM ledger.note_hold(changed, p_kind, p_key, p_journal, p_asked, p_rest);
END;
$$;

CREATE FUNCTION ledger.note_hold(
    p_hold ledger.hold, p_kind text, p_key text, p_journal uuid, p_asked bigint, p_rest boolean
) RETURNS void
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO ledger.hold_change (hold_id, kind, change_key, journal_id, asked, asked_rest,
        captured, released, state, expires_at, booked, held, available, last_seq, changed_at)
    SELECT (p_hold).id, p_kind, p_key, p_journal, p_asked, p_rest, (p_hold).captured,
        (p_hold).released, (p_hold).state, (p_hold).expires_at, n.booked, n.held, n.available,
        n.last_seq, date_trunc('milliseconds', clock_timestamp())
    FROM ledger.balance_now((p_hold).account_id) AS n;
$$;

CREATE FUNCTION ledger.place_hold(
    p_id uuid, p_account uuid, p_amount bigint, p_currency text, p_movement uuid,
    p_expires timestamptz, p_ending text, p_by text, p_key text, p_longest interval,
    OUT outcome text, OUT hold_id uuid, OUT available bigint
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    owner ledger.account;
    floor bigint;
    placed ledger.hold;
BEGIN
    PERFORM FROM ledger.balance AS b WHERE b.account_id = p_account FOR UPDATE;
    SELECT h.* INTO placed FROM ledger.hold_change AS c JOIN ledger.hold AS h ON h.id = c.hold_id
    WHERE c.change_key = p_key;
    IF FOUND THEN
        hold_id := placed.id;
        outcome := CASE WHEN EXISTS (SELECT FROM ledger.hold_change AS c
            WHERE c.change_key = p_key AND c.kind = 'placed' AND c.expires_at = p_expires)
            AND (placed.account_id, placed.amount, placed.currency, placed.movement_id,
                placed.ending) = (p_account, p_amount, p_currency, p_movement, p_ending)
            THEN 'SAME' ELSE 'KEY_REUSED' END;
        RETURN;
    END IF;
    SELECT a.* INTO owner FROM ledger.account AS a WHERE a.id = p_account;
    SELECT n.available INTO available FROM ledger.balance_now(p_account) AS n;
    SELECT b.lowest INTO floor FROM ledger.balance AS b WHERE b.account_id = p_account;
    outcome := CASE
        WHEN owner.id IS NULL THEN 'ACCOUNT_NOT_FOUND'
        WHEN owner.currency <> p_currency THEN 'CURRENCY_MISMATCH'
        WHEN owner.status = 'closed' THEN 'ACCOUNT_CLOSED'
        WHEN ledger.is_blocked(owner.status,
            CASE owner.normal_side WHEN 'debit' THEN 'credit' ELSE 'debit' END)
            THEN 'ACCOUNT_BLOCKED'
        WHEN p_expires <= clock_timestamp()
            OR (p_ending = 'time' AND p_expires > clock_timestamp() + p_longest)
            THEN 'INVALID_EXPIRES_AT'
        WHEN floor IS NOT NULL AND available < p_amount THEN 'INSUFFICIENT_FUNDS'
        ELSE 'DONE' END;
    IF outcome = 'DONE' THEN
        INSERT INTO ledger.hold AS h (id, account_id, amount, currency, movement_id, placed_by,
            expires_at, ending)
        VALUES (p_id, p_account, p_amount, p_currency, p_movement, p_by, p_expires, p_ending)
        RETURNING h.* INTO placed;
        PERFORM ledger.change_held(p_account, p_amount);
        PERFORM ledger.note_hold(placed, 'placed', p_key, NULL, p_amount, false);
        hold_id := p_id;
    END IF;
END;
$$;

-- Locks the balance of the account of a hold and reads the hold.
CREATE FUNCTION ledger.take_hold(p_hold uuid) RETURNS ledger.hold
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found ledger.hold;
BEGIN
    PERFORM FROM ledger.balance AS b WHERE b.account_id =
        (SELECT h.account_id FROM ledger.hold AS h WHERE h.id = p_hold) FOR UPDATE;
    SELECT h.* INTO found FROM ledger.hold AS h WHERE h.id = p_hold;
    RETURN found;
END;
$$;

-- Gives back an amount, or the whole rest where none is named.
CREATE FUNCTION ledger.release_hold(p_hold uuid, p_amount bigint, p_currency text, p_key text)
RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found ledger.hold := ledger.take_hold(p_hold);
    earlier ledger.hold_change;
    answer text;
    rest bigint := found.amount - found.captured - found.released;
BEGIN
    SELECT c.* INTO earlier FROM ledger.hold_change AS c WHERE c.change_key = p_key;
    answer := CASE
        WHEN earlier.change_key IS NOT NULL THEN CASE
            WHEN (earlier.hold_id, earlier.kind) = (p_hold, 'released')
                AND earlier.asked IS NOT DISTINCT FROM p_amount THEN 'SAME'
            ELSE 'KEY_REUSED' END
        WHEN found.id IS NULL THEN 'HOLD_NOT_FOUND'
        WHEN p_currency IS NOT NULL AND found.currency <> p_currency THEN 'CURRENCY_MISMATCH'
        WHEN NOT ledger.is_usable(found.state, found.ending, found.expires_at)
            THEN 'HOLD_NOT_ACTIVE'
        WHEN p_amount > rest THEN 'HOLD_EXCEEDED'
        WHEN p_amount <= 0 THEN 'INVALID_AMOUNT'
        ELSE 'DONE' END;
    IF answer = 'DONE' THEN
        PERFORM ledger.change_held(found.account_id, -coalesce(p_amount, rest));
        PERFORM ledger.change_hold(p_hold, 'released', 0, coalesce(p_amount, rest), NULL, p_key,
            NULL, p_amount, false);
    END IF;
    RETURN answer;
END;
$$;

-- Moves the end of a hold to a later time. Only the module that placed it can do so.
CREATE FUNCTION ledger.extend_hold(
    p_hold uuid, p_expires timestamptz, p_by text, p_key text, p_longest interval
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found ledger.hold := ledger.take_hold(p_hold);
    earlier ledger.hold_change;
    answer text;
BEGIN
    SELECT c.* INTO earlier FROM ledger.hold_change AS c WHERE c.change_key = p_key;
    answer := CASE
        WHEN earlier.change_key IS NOT NULL THEN CASE
            WHEN (earlier.hold_id, earlier.kind, earlier.expires_at)
                = (p_hold, 'extended', p_expires) THEN 'SAME' ELSE 'KEY_REUSED' END
        WHEN found.id IS NULL THEN 'HOLD_NOT_FOUND'
        -- The hold of another module is answered as one that does not exist.
        WHEN found.placed_by <> p_by THEN 'HOLD_NOT_FOUND'
        WHEN NOT ledger.is_usable(found.state, found.ending, found.expires_at)
            THEN 'HOLD_NOT_ACTIVE'
        WHEN p_expires <= found.expires_at OR p_expires <= clock_timestamp()
            OR (found.ending = 'time' AND p_expires > found.placed_at + p_longest)
            THEN 'INVALID_EXPIRES_AT'
        ELSE 'DONE' END;
    IF answer = 'DONE' THEN
        PERFORM ledger.change_hold(p_hold, 'extended', 0, 0, p_expires, p_key, NULL, NULL,
            false);
    END IF;
    RETURN answer;
END;
$$;

-- Ends holds whose time has passed, and names those that wait for a decision once for each
-- expiry time. Whoever comes first of a capture and this sweep wins; the other finds the result.
CREATE FUNCTION ledger.sweep_holds(p_most integer)
RETURNS TABLE (hold_id uuid, movement_id uuid, kind text, amount bigint, currency text,
    expires_at timestamptz)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    due uuid[];
    one ledger.hold;
    rest bigint;
BEGIN
    SELECT array_agg(d.id) INTO due FROM (SELECT h.id FROM ledger.hold AS h
        WHERE h.state = 'active' AND (h.ending = 'time' OR h.overdue_for IS DISTINCT FROM
            h.expires_at) AND h.expires_at <= clock_timestamp()
        ORDER BY h.expires_at LIMIT p_most) AS d;
    PERFORM FROM ledger.balance AS b WHERE b.account_id IN
        (SELECT h.account_id FROM ledger.hold AS h WHERE h.id = ANY (due))
        ORDER BY b.account_id FOR UPDATE;
    FOR one IN SELECT h.* FROM ledger.hold AS h WHERE h.id = ANY (due) AND h.state = 'active'
        AND (h.ending = 'time' OR h.overdue_for IS DISTINCT FROM h.expires_at)
        AND h.expires_at <= clock_timestamp() ORDER BY h.account_id, h.id
    LOOP
        rest := one.amount - one.captured - one.released;
        IF one.ending = 'time' THEN
            kind := 'expired';
            PERFORM ledger.change_held(one.account_id, -rest);
            PERFORM ledger.change_hold(one.id, kind, 0, rest, NULL, NULL, NULL, NULL, false);
        ELSE
            kind := 'overdue';
            PERFORM ledger.change_hold(one.id, kind, 0, 0, NULL, NULL, NULL, NULL, false);
        END IF;
        hold_id := one.id;
        movement_id := one.movement_id;
        amount := rest;
        currency := one.currency;
        expires_at := one.expires_at;
        RETURN NEXT;
    END LOOP;
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON ledger.hold, ledger.hold_change FROM ledger_write;
GRANT EXECUTE ON FUNCTION
    ledger.place_hold(uuid, uuid, bigint, text, uuid, timestamptz, text, text, text, interval),
    ledger.release_hold(uuid, bigint, text, text),
    ledger.extend_hold(uuid, timestamptz, text, text, interval),
    ledger.sweep_holds(integer)
    TO ledger_write;

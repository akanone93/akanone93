-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Counters of limits and what movements have taken from them. The module names the maximum with
-- each entry; the database adds up, and refuses an entry that does not fit. The role of the
-- module can neither write a counter nor change an entry. A right on single columns is not
-- allowed, so triggers hold the columns that only the owner of the tables may set.

SELECT kit.add_module('pricing');

-- Instants travel as milliseconds since 1970. The largest number stands for "without an end".
CREATE FUNCTION pricing.at(ms bigint) RETURNS timestamptz
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE WHEN ms = 9223372036854775807 THEN 'infinity'::timestamptz
        ELSE to_timestamp(ms::double precision / 1000) END;
$$;
CREATE FUNCTION pricing.ms(at timestamptz) RETURNS bigint
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE WHEN at = 'infinity' THEN 9223372036854775807
        ELSE round(extract(epoch FROM at) * 1000)::bigint END;
$$;
GRANT EXECUTE ON FUNCTION pricing.at(bigint), pricing.ms(timestamptz)
    TO pricing_write, pricing_read;

CREATE TABLE pricing.counters (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    limit_code text NOT NULL CHECK (length(limit_code) BETWEEN 1 AND 70),
    scope text NOT NULL CHECK (scope IN ('party', 'wallet', 'device', 'outlet', 'agent',
        'merchant', 'channel', 'pair', 'institution')),
    scope_value text NOT NULL CHECK (length(scope_value) BETWEEN 1 AND 64),
    measure text NOT NULL CHECK (measure IN ('amount', 'count', 'balance', 'receivers')),
    -- XXX is the code of the register for "no currency".
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    period text NOT NULL CHECK (period IN ('hour', 'day', 'week', 'month', 'year', 'rolling_24h',
        'rolling_30d', 'always')),
    period_end timestamptz NOT NULL,
    window_ms bigint GENERATED ALWAYS AS (CASE period
        WHEN 'rolling_24h' THEN 86400000 WHEN 'rolling_30d' THEN 2592000000 END) STORED,
    used bigint NOT NULL DEFAULT 0 CONSTRAINT counters_used CHECK (used >= 0),
    reserved bigint NOT NULL DEFAULT 0 CONSTRAINT counters_reserved CHECK (reserved >= 0),
    -- Movements up to this moment have left a rolling period and count no more.
    counted_from timestamptz NOT NULL DEFAULT '-infinity',
    cause_id uuid NOT NULL,
    CONSTRAINT counters_unit CHECK ((currency = 'XXX') = (measure IN ('count', 'receivers'))),
    CONSTRAINT counters_end CHECK (
        (period_end = 'infinity') = (period IN ('rolling_24h', 'rolling_30d', 'always'))),
    CONSTRAINT counters_one UNIQUE
        (scope_value, limit_code, scope, measure, currency, period, period_end)
);
SELECT kit.keep('pricing.counters', 'state');
CREATE TABLE pricing.reservations (
    movement_id uuid PRIMARY KEY,
    movement_type text NOT NULL CHECK (length(movement_type) BETWEEN 1 AND 64),
    sent bigint NOT NULL CHECK (sent > 0),
    sent_currency text NOT NULL CHECK (sent_currency ~ '^[A-Z]{3}$'),
    received bigint NOT NULL CHECK (received > 0),
    received_currency text NOT NULL CHECK (received_currency ~ '^[A-Z]{3}$'),
    at timestamptz NOT NULL,
    state text NOT NULL DEFAULT 'reserved'
        CHECK (state IN ('reserved', 'confirmed', 'released', 'returned')),
    cause_id uuid NOT NULL
);
SELECT kit.keep('pricing.reservations', 'state');
CREATE TABLE pricing.entries (
    movement_id uuid NOT NULL REFERENCES pricing.reservations,
    counter_id uuid NOT NULL REFERENCES pricing.counters,
    amount bigint NOT NULL CONSTRAINT entries_amount CHECK (amount >= 0),
    -- Nothing if the counter only counts, or if a stronger approval allows more.
    maximum bigint CHECK (maximum >= 0),
    balance bigint,
    receiver text CHECK (length(receiver) BETWEEN 1 AND 64),
    frees boolean NOT NULL,
    at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (movement_id, counter_id)
);
CREATE INDEX entries_by_counter ON pricing.entries (counter_id, at);
SELECT kit.keep('pricing.entries', 'history');

-- Only the functions of the owner count. The role of the module opens empty counters and open
-- reservations; of a reservation it changes the state alone, and of a counter nothing.
CREATE FUNCTION pricing.guard_counter() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF current_user = 'wallet_owner' THEN
        RETURN NEW;
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.used = 0 AND NEW.reserved = 0 AND NEW.counted_from = '-infinity' THEN
            RETURN NEW;
        END IF;
    -- A generated column has no value yet before the update.
    ELSIF to_jsonb(NEW) - 'cause_id' - 'window_ms' = to_jsonb(OLD) - 'cause_id' - 'window_ms' THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'a counter is changed by its entries only'
        USING ERRCODE = 'insufficient_privilege';
END;
$$;
CREATE TRIGGER columns_guarded BEFORE INSERT OR UPDATE ON pricing.counters
    FOR EACH ROW EXECUTE FUNCTION pricing.guard_counter();
ALTER TABLE pricing.counters ENABLE ALWAYS TRIGGER columns_guarded;

CREATE FUNCTION pricing.guard_reservation() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF current_user = 'wallet_owner' THEN
        RETURN NEW;
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.state = 'reserved' THEN
            RETURN NEW;
        END IF;
    ELSIF to_jsonb(NEW) - 'cause_id' - 'state' = to_jsonb(OLD) - 'cause_id' - 'state' THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'of a reservation only the state changes'
        USING ERRCODE = 'insufficient_privilege';
END;
$$;
CREATE TRIGGER columns_guarded BEFORE INSERT OR UPDATE ON pricing.reservations
    FOR EACH ROW EXECUTE FUNCTION pricing.guard_reservation();
ALTER TABLE pricing.reservations ENABLE ALWAYS TRIGGER columns_guarded;

-- What has left a rolling period between two moments, by the movements that still count.
CREATE FUNCTION pricing.gone(counter uuid, after_at timestamptz, until_at timestamptz)
RETURNS bigint
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(sum(e.amount), 0)::bigint FROM pricing.entries AS e
    JOIN pricing.reservations AS r ON r.movement_id = e.movement_id
    WHERE e.counter_id = counter AND e.at > after_at AND e.at <= until_at
        AND (r.state = 'confirmed' OR (r.state = 'returned' AND NOT e.frees));
$$;

-- How many different receivers count; a reserved movement counts without regard to its age.
CREATE FUNCTION pricing.receivers(counter uuid, after_at timestamptz) RETURNS bigint
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT count(DISTINCT e.receiver) FROM pricing.entries AS e
    JOIN pricing.reservations AS r ON r.movement_id = e.movement_id
    WHERE e.counter_id = counter AND (r.state = 'reserved' OR (e.at > after_at
        AND (r.state = 'confirmed' OR (r.state = 'returned' AND NOT e.frees))));
$$;
GRANT EXECUTE ON FUNCTION pricing.gone(uuid, timestamptz, timestamptz),
    pricing.receivers(uuid, timestamptz) TO pricing_write, pricing_read;

-- Takes an entry from its counter, or refuses it. The lock on the counter puts movements that
-- run at the same moment one after the other.
CREATE FUNCTION pricing.take_entry() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    counter pricing.counters%ROWTYPE;
    movement pricing.reservations%ROWTYPE;
    from_at timestamptz;
    now_used bigint;
    total bigint;
BEGIN
    SELECT * INTO counter FROM pricing.counters AS c WHERE c.id = NEW.counter_id FOR UPDATE;
    SELECT * INTO movement FROM pricing.reservations AS r
        WHERE r.movement_id = NEW.movement_id FOR UPDATE;
    IF movement.state IS DISTINCT FROM 'reserved' OR movement.at <> NEW.at THEN
        RAISE EXCEPTION 'entry without an open reservation'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'entries_open_reservation';
    END IF;
    IF NEW.at >= counter.period_end THEN
        RAISE EXCEPTION 'entry after the end of its period'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'entries_in_period';
    END IF;
    IF (NEW.balance IS NULL) = (counter.measure = 'balance')
        OR (NEW.receiver IS NULL) = (counter.measure = 'receivers')
        OR (counter.measure IN ('count', 'receivers') AND NEW.amount <> 1) THEN
        RAISE EXCEPTION 'entry does not fit its counter'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'entries_fit_counter';
    END IF;
    from_at := counter.counted_from;
    now_used := counter.used;
    IF counter.window_ms IS NOT NULL THEN
        from_at := greatest(from_at, NEW.at - counter.window_ms * interval '1 millisecond');
        now_used := now_used - pricing.gone(counter.id, counter.counted_from, from_at);
    END IF;
    total := CASE counter.measure
        WHEN 'balance' THEN NEW.balance + counter.reserved + NEW.amount
        WHEN 'receivers' THEN pricing.receivers(counter.id, from_at)
            + CASE WHEN EXISTS (
                SELECT FROM pricing.entries AS e
                JOIN pricing.reservations AS r ON r.movement_id = e.movement_id
                WHERE e.counter_id = counter.id AND e.receiver = NEW.receiver
                    AND (r.state = 'reserved' OR (e.at > from_at
                        AND (r.state = 'confirmed' OR (r.state = 'returned' AND NOT e.frees))))
            ) THEN 0 ELSE 1 END
        ELSE now_used + counter.reserved + NEW.amount END;
    IF total > NEW.maximum THEN
        RAISE EXCEPTION 'above the maximum'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'entries_within_maximum';
    END IF;
    UPDATE pricing.counters AS c SET used = now_used, reserved = c.reserved + NEW.amount,
        counted_from = from_at WHERE c.id = counter.id;
    RETURN NEW;
END;
$$;
CREATE TRIGGER entry_taken BEFORE INSERT ON pricing.entries
    FOR EACH ROW EXECUTE FUNCTION pricing.take_entry();
ALTER TABLE pricing.entries ENABLE ALWAYS TRIGGER entry_taken;

-- A reservation ends once: confirmed or released; what was confirmed can be returned once.
-- Every counter follows in the same statement.
CREATE FUNCTION pricing.settle_entries() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    entry record;
    is_over boolean;
BEGIN
    IF (OLD.state, NEW.state) NOT IN (
        ('reserved', 'confirmed'), ('reserved', 'released'), ('confirmed', 'returned')) THEN
        RAISE EXCEPTION 'state refused'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'reservations_order';
    END IF;
    FOR entry IN
        SELECT e.amount, e.frees, e.at, c.id, c.measure, c.counted_from FROM pricing.entries AS e
        JOIN pricing.counters AS c ON c.id = e.counter_id
        WHERE e.movement_id = NEW.movement_id ORDER BY c.id FOR UPDATE OF c
    LOOP
        -- A balance is counted by the ledger; a movement that left a rolling period is over.
        is_over := entry.measure = 'balance' OR entry.at <= entry.counted_from;
        IF OLD.state = 'reserved' THEN
            UPDATE pricing.counters AS c SET reserved = c.reserved - entry.amount,
                used = c.used + CASE WHEN NEW.state = 'confirmed' AND NOT is_over
                    THEN entry.amount ELSE 0 END
            WHERE c.id = entry.id;
        ELSIF entry.frees AND NOT is_over THEN
            UPDATE pricing.counters AS c SET used = c.used - entry.amount WHERE c.id = entry.id;
        END IF;
    END LOOP;
    RETURN NEW;
END;
$$;
CREATE TRIGGER entries_settled BEFORE UPDATE ON pricing.reservations
    FOR EACH ROW EXECUTE FUNCTION pricing.settle_entries();
ALTER TABLE pricing.reservations ENABLE ALWAYS TRIGGER entries_settled;

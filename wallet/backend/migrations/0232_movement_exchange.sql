-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Exchange between two wallets of one person. The quote keeps the given amount in its own
-- currency; what is received, the margin in the given currency and the rate are fixed here.
-- A conversion is completed only with a journal of exactly these amounts, each currency
-- balanced for itself. The role of the module does not write the table.

CREATE TABLE movement.exchange_quote (
    quote_id uuid PRIMARY KEY REFERENCES movement.quote (id),
    currency text NOT NULL CHECK (length(currency) = 3),
    received bigint NOT NULL CHECK (received > 0),
    margin bigint NOT NULL CHECK (margin >= 0),
    rate text NOT NULL CHECK (length(rate) BETWEEN 1 AND 80),
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.exchange_quote', 'history');

-- The decimals of a currency, as the money library of this release knows them.
CREATE FUNCTION movement.decimals(p_currency text) RETURNS integer
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE
        WHEN p_currency LIKE 'XP_' OR p_currency IN ('BIF', 'CLP', 'DJF', 'GNF', 'ISK', 'JPY',
            'KMF', 'KRW', 'PYG', 'RWF', 'UGX', 'UYI', 'VND', 'VUV', 'XAF', 'XOF') THEN 0
        WHEN p_currency IN ('BHD', 'IQD', 'JOD', 'KWD', 'LYD', 'OMR', 'TND') THEN 3
        WHEN p_currency IN ('CLF', 'UYW') THEN 4
        ELSE 2 END;
$$;

-- What an exchange of this amount gives at the newest usable rate of the pair and this margin:
-- the customer's rate and the amounts, each rounded down. Nothing without such a rate.
CREATE FUNCTION movement.exchanged(
    p_from text, p_to text, p_amount bigint, p_ppm bigint, p_at bigint,
    OUT received numeric, OUT margin numeric, OUT shown text)
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r record;
    mid numeric;
    rate numeric;
    shift integer := movement.decimals(p_to) - movement.decimals(p_from);
    one constant numeric := 1000000000000;
BEGIN
    SELECT x.base, x.mid, x.state, p.suspended_at INTO r
        FROM pricing.rates AS x
        JOIN pricing.rate_pairs AS p ON p.base = x.base AND p.quote = x.quote
        WHERE x.base IN (p_from, p_to) AND x.quote IN (p_from, p_to)
            AND x.read_at <= pricing.at(p_at)
        ORDER BY x.read_at DESC, x.id DESC LIMIT 1;
    IF NOT FOUND OR r.state <> 'usable' OR r.suspended_at IS NOT NULL
        OR p_ppm IS NULL OR p_ppm NOT BETWEEN 0 AND 999999
    THEN
        RETURN;
    END IF;
    mid := trunc(r.mid::numeric * one);
    rate := CASE WHEN r.base = p_from
        THEN div(mid * (1000000 - p_ppm) * one, one * 1000000)
        ELSE div(one * (1000000 - p_ppm) * one, mid * 1000000) END;
    received := div(p_amount * rate * (10::numeric ^ greatest(shift, 0))::bigint,
        one * (10::numeric ^ greatest(-shift, 0))::bigint);
    margin := div(p_amount::numeric * p_ppm, 1000000);
    shown := format('1 %s = %s %s', p_from, trim_scale(rate * 0.000000000001), p_to);
END;
$$;

CREATE FUNCTION movement.put_exchange(
    p_quote uuid, p_currency text, p_received bigint, p_margin bigint, p_rate text, p_ppm bigint)
RETURNS void LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    q movement.quote%ROWTYPE;
    due record;
BEGIN
    SELECT * INTO q FROM movement.quote AS x
        WHERE x.id = p_quote AND x.movement_type IN ('fx_conversion', 'remit_out')
            AND x.currency <> p_currency AND p_margin < x.amount
            AND (x.movement_type = 'remit_out' OR x.total = x.amount)
            AND NOT EXISTS (SELECT FROM movement.movement AS m WHERE m.quote_id = x.id);
    IF NOT FOUND THEN
        RAISE EXCEPTION 'no exchange for this quote' USING ERRCODE = 'check_violation';
    END IF;
    SELECT * INTO due
        FROM movement.exchanged(q.currency, p_currency, q.amount, p_ppm, q.created_ms);
    IF (due.received, due.margin, due.shown)
        IS DISTINCT FROM (p_received::numeric, p_margin::numeric, p_rate)
    THEN
        RAISE EXCEPTION 'not the amounts of the stored rate' USING ERRCODE = 'check_violation';
    END IF;
    INSERT INTO movement.exchange_quote (quote_id, currency, received, margin, rate)
    VALUES (p_quote, p_currency, p_received, p_margin, p_rate);
END;
$$;

CREATE FUNCTION movement.guard_exchange_new() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.movement_type IN ('fx_conversion', 'remit_out')
        AND NOT EXISTS (SELECT FROM movement.exchange_quote AS q WHERE q.quote_id = NEW.quote_id)
    THEN
        RAISE EXCEPTION 'no exchange for this movement' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER b_exchange BEFORE INSERT ON movement.movement
    FOR EACH ROW EXECUTE FUNCTION movement.guard_exchange_new();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER b_exchange;

CREATE FUNCTION movement.guard_exchange() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    e movement.exchange_quote%ROWTYPE;
BEGIN
    IF NEW.movement_type NOT IN ('fx_conversion', 'remit_out') OR NEW.state <> 'completed'
        OR OLD.state = 'completed'
    THEN
        RETURN NULL;
    END IF;
    SELECT * INTO e FROM movement.exchange_quote AS x WHERE x.quote_id = NEW.quote_id;
    IF (SELECT ARRAY[
            count(DISTINCT j.id),
            coalesce(sum(l.amount) FILTER (WHERE l.currency = NEW.currency AND l.side = 'debit'), 0),
            coalesce(sum(l.amount) FILTER (WHERE l.currency = NEW.currency AND l.side = 'credit'), 0),
            coalesce(sum(l.amount) FILTER (WHERE l.currency = e.currency AND l.side = 'debit'), 0),
            coalesce(sum(l.amount) FILTER (WHERE l.currency = e.currency AND l.side = 'credit'), 0)]
        FROM ledger.journal AS j JOIN ledger.line AS l ON l.journal_id = j.id
        WHERE j.movement_id = NEW.id)
        IS DISTINCT FROM ARRAY[1, NEW.total, NEW.total, e.received, e.received]::numeric[]
    THEN
        RAISE EXCEPTION 'the journal is not the exchange' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NULL;
END;
$$;
CREATE CONSTRAINT TRIGGER c_exchange AFTER UPDATE ON movement.movement
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION movement.guard_exchange();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER c_exchange;

REVOKE INSERT, UPDATE, DELETE ON movement.exchange_quote FROM movement_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;
GRANT EXECUTE ON FUNCTION movement.put_exchange(uuid, text, bigint, bigint, text, bigint)
    TO movement_write;

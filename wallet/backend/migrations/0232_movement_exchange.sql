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

CREATE FUNCTION movement.put_exchange(
    p_quote uuid, p_currency text, p_received bigint, p_margin bigint, p_rate text)
RETURNS void LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM movement.quote AS q WHERE q.id = p_quote AND q.movement_type = 'fx_conversion'
        AND q.currency <> p_currency AND p_margin < q.amount AND q.total = q.amount
        AND NOT EXISTS (SELECT FROM movement.movement AS m WHERE m.quote_id = q.id);
    IF NOT FOUND THEN
        RAISE EXCEPTION 'no exchange for this quote' USING ERRCODE = 'check_violation';
    END IF;
    INSERT INTO movement.exchange_quote (quote_id, currency, received, margin, rate)
    VALUES (p_quote, p_currency, p_received, p_margin, p_rate);
END;
$$;

CREATE FUNCTION movement.guard_exchange_new() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.movement_type = 'fx_conversion'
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
    IF NEW.movement_type <> 'fx_conversion' OR NEW.state <> 'completed'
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
        IS DISTINCT FROM ARRAY[1, NEW.amount, NEW.amount, e.received, e.received]::numeric[]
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
GRANT EXECUTE ON FUNCTION movement.put_exchange(uuid, text, bigint, bigint, text)
    TO movement_write;

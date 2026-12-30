-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Payments to merchants and their refunds (movement.md §15.4, MOV-044).

-- What the merchant port said of a quote: whose it is and which account counts.
CREATE TABLE movement.shop_quote (
    quote_id uuid PRIMARY KEY REFERENCES movement.quote (id),
    merchant_id uuid NOT NULL,
    account text NOT NULL CHECK (account IN ('2200', '2210')),
    original_id uuid REFERENCES movement.movement (id),
    until_ms bigint,
    cause_id uuid NOT NULL,
    CONSTRAINT shop_quote_refund CHECK ((original_id IS NULL) = (until_ms IS NULL))
);
SELECT kit.keep('movement.shop_quote', 'history');
CREATE INDEX shop_quote_original ON movement.shop_quote (original_id)
    WHERE original_id IS NOT NULL;

CREATE FUNCTION movement.guard_shop_quote() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    q movement.quote%ROWTYPE;
BEGIN
    SELECT * INTO q FROM movement.quote WHERE id = NEW.quote_id;
    -- The merchant pays fee and tax out of the amount.
    IF q.movement_type = 'merchant_payment' AND NEW.original_id IS NULL
        AND q.total = q.amount AND q.received + q.fee + q.tax = q.amount THEN
        RETURN NEW;
    END IF;
    -- A refund goes from the merchant of a completed payment back to its payer, without charges.
    IF q.movement_type = 'refund' AND q.fee = 0 AND q.tax = 0 AND q.total = q.amount
        AND q.received = q.amount AND q.created_ms < NEW.until_ms
        AND EXISTS (SELECT FROM movement.movement AS m
            JOIN movement.shop_quote AS s ON s.quote_id = m.quote_id
            WHERE m.id = NEW.original_id AND m.movement_type = 'merchant_payment'
                AND m.state = 'completed' AND s.merchant_id = NEW.merchant_id
                AND m.destination_party = q.party AND m.party = q.destination_party
                AND m.source = q.destination AND m.currency = q.currency) THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'not a payment to a merchant or its refund' USING ERRCODE = 'check_violation';
END;
$$;
CREATE TRIGGER guard_shop_quote BEFORE INSERT ON movement.shop_quote
    FOR EACH ROW EXECUTE FUNCTION movement.guard_shop_quote();

CREATE FUNCTION movement.put_shop(
    p_quote uuid, p_merchant uuid, p_account text, p_original uuid, p_until bigint)
RETURNS void LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO movement.shop_quote (quote_id, merchant_id, account, original_id, until_ms)
    VALUES (p_quote, p_merchant, p_account, p_original, p_until);
$$;

-- A refund takes its amount from the sum row of its payment as soon as it is stored (MOV-044):
-- never above what the merchant got, however many run at once.
CREATE FUNCTION movement.count_refund() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    s movement.shop_quote%ROWTYPE;
BEGIN
    SELECT * INTO s FROM movement.shop_quote WHERE quote_id = NEW.quote_id;
    IF NOT FOUND OR (NEW.movement_type = 'refund') <> (s.original_id IS NOT NULL) THEN
        RAISE EXCEPTION 'no merchant for this movement' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.movement_type = 'refund' THEN
        IF NEW.created_ms >= s.until_ms THEN
            RAISE EXCEPTION 'the time of refunds is over' USING ERRCODE = 'check_violation';
        END IF;
        INSERT INTO movement.given_back (original_id, currency, got)
            SELECT m.id, m.currency, m.received FROM movement.movement AS m
            WHERE m.id = s.original_id
            ON CONFLICT DO NOTHING;
        UPDATE movement.given_back SET given = given + NEW.amount
            WHERE original_id = s.original_id;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER b_count_refund BEFORE INSERT ON movement.movement
    FOR EACH ROW WHEN (NEW.movement_type IN ('merchant_payment', 'refund'))
    EXECUTE FUNCTION movement.count_refund();

-- A refund that ends without money moving gives its part back.
CREATE FUNCTION movement.free_refund() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE movement.given_back AS g SET given = g.given - NEW.amount
        FROM movement.shop_quote AS s
        WHERE s.quote_id = NEW.quote_id AND g.original_id = s.original_id;
    RETURN NULL;
END;
$$;
CREATE TRIGGER free_refund AFTER UPDATE OF state ON movement.movement
    FOR EACH ROW WHEN (NEW.movement_type = 'refund' AND OLD.state IS DISTINCT FROM NEW.state
        AND NEW.state IN ('refused', 'failed', 'cancelled', 'expired'))
    EXECUTE FUNCTION movement.free_refund();

REVOKE INSERT, UPDATE, DELETE ON movement.shop_quote FROM movement_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;
GRANT EXECUTE ON FUNCTION movement.put_shop(uuid, uuid, text, uuid, bigint) TO movement_write;

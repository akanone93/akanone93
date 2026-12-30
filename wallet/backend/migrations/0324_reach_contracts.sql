-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Contracts of the window (reach.md §5.7): the price of a sale with mark-up is fixed at signing
-- (RCH-072), a late amount goes to 2510 for charity and to no other account, and the expected
-- profit of a period stands as it was said while the actual one is written once (RCH-073).

CREATE TABLE reach.sale (
    sale_id uuid PRIMARY KEY,
    product_code text NOT NULL CHECK (product_code ~ '^[a-z][a-z0-9_]{0,39}$'),
    window_code text NOT NULL CHECK (window_code ~ '^[a-z][a-z0-9_]{0,39}$'),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    price_minor bigint NOT NULL CHECK (price_minor > 0),
    cause_id uuid NOT NULL,
    UNIQUE (sale_id, currency)
);
SELECT kit.keep('reach.sale', 'history');

CREATE TABLE reach.late_amount (
    charge_id uuid PRIMARY KEY,
    sale_id uuid NOT NULL,
    currency text NOT NULL,
    amount_minor bigint NOT NULL CHECK (amount_minor > 0),
    account text NOT NULL DEFAULT '2510' CHECK (account = '2510'),
    day date NOT NULL DEFAULT current_date,
    cause_id uuid NOT NULL,
    FOREIGN KEY (sale_id, currency) REFERENCES reach.sale (sale_id, currency)
);
SELECT kit.keep('reach.late_amount', 'history');
CREATE INDEX late_amount_sale ON reach.late_amount (sale_id, currency);
CREATE INDEX late_amount_day ON reach.late_amount (day);

CREATE TABLE reach.profit (
    window_code text NOT NULL CHECK (window_code ~ '^[a-z][a-z0-9_]{0,39}$'),
    product_code text NOT NULL CHECK (product_code ~ '^[a-z][a-z0-9_]{0,39}$'),
    period_from date NOT NULL,
    period_to date NOT NULL,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    expected_minor bigint NOT NULL CHECK (expected_minor >= 0),
    -- A shared profit can be a loss.
    actual_minor bigint,
    cause_id uuid NOT NULL,
    CHECK (period_to >= period_from),
    PRIMARY KEY (product_code, period_from, period_to, currency)
);
SELECT kit.keep('reach.profit', 'state');
CREATE INDEX profit_window ON reach.profit (window_code, period_from);

CREATE FUNCTION reach.guard_profit() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.actual_minor IS NOT NULL THEN
            RAISE EXCEPTION 'profit is expected first' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.actual_minor IS NOT NULL
        OR (NEW.window_code, NEW.product_code, NEW.period_from, NEW.period_to, NEW.currency,
            NEW.expected_minor) IS DISTINCT FROM (OLD.window_code, OLD.product_code,
            OLD.period_from, OLD.period_to, OLD.currency, OLD.expected_minor) THEN
        RAISE EXCEPTION 'profit is written once' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER reach_guard BEFORE INSERT OR UPDATE ON reach.profit
    FOR EACH ROW EXECUTE FUNCTION reach.guard_profit();
ALTER TABLE reach.profit ENABLE ALWAYS TRIGGER reach_guard;

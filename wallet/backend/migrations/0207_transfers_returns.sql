-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The credit of a returned transfer abroad (TRF-035): at most one for a transfer, only of a
-- returned one, in the currency that was sent, and at the original rule the amount sent.
CREATE TABLE transfer.remit_return (
    cause_id uuid NOT NULL,
    movement_id text PRIMARY KEY REFERENCES transfer.remittance (movement_id),
    return_movement_id text NOT NULL UNIQUE
        CHECK (return_movement_id ~ '^mov_[0-9a-z]{26}$' AND return_movement_id <> movement_id),
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    credited_at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
SELECT kit.keep('transfer.remit_return', 'history');

CREATE FUNCTION transfer.guard_remit_return() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM transfer.remittance r
        JOIN transfer.remit_quote x ON x.quote_id = r.quote_id
        JOIN transfer.prepared p ON p.quote_id = r.quote_id
        WHERE r.movement_id = NEW.movement_id AND r.state = 'returned'
            AND p.currency = NEW.currency
            AND (x.return_rate_rule <> 'original' OR p.amount = NEW.amount)) THEN
        RAISE EXCEPTION 'not the credit of a returned transfer' USING ERRCODE = 'WC003';
    END IF;
    NEW.credited_at := transaction_timestamp();
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON transfer.remit_return
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_remit_return();

CREATE INDEX remittance_returned ON transfer.remittance (movement_id) WHERE state = 'returned';

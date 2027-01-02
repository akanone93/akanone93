-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A reversal finds that the receiver has spent a part of the money (MOV-043). What is there goes
-- back; the rest is a claim on the receiver, which `support` keeps as a case without a booking.

CREATE TABLE movement.reversal_claim (
    movement_id uuid PRIMARY KEY REFERENCES movement.reversal (movement_id),
    -- One claim for each original: what comes later is set against it.
    original_id uuid NOT NULL UNIQUE REFERENCES movement.movement (id),
    amount bigint NOT NULL CHECK (amount > 0),
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.reversal_claim', 'history');

-- A claim is born with its reversal, and both are never above what the receiver got.
CREATE FUNCTION movement.guard_reversal_claim() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM movement.reversal AS v
            JOIN movement.movement AS m ON m.id = v.movement_id
            JOIN movement.given_back AS g ON g.original_id = v.original_id
            WHERE v.movement_id = NEW.movement_id AND v.original_id = NEW.original_id
                AND m.state = 'received' AND NEW.amount <= g.got - g.given) THEN
        RAISE EXCEPTION 'not the rest of a reversal' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON movement.reversal_claim
    FOR EACH ROW EXECUTE FUNCTION movement.guard_reversal_claim();

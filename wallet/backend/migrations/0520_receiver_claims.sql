-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- What a reversal could not take back is a claim on the receiver: a case without a booking
-- (MOV-043).

CREATE TABLE support.receiver_claim (
    -- The reversal that found the money gone.
    movement_id uuid PRIMARY KEY,
    original_id uuid NOT NULL UNIQUE,
    -- Who owes it, where the receiver is a customer.
    party_id uuid,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3,4}$'),
    amount bigint NOT NULL CHECK (amount > 0),
    opened_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    -- 1 in the queue of staff, 2 taken from it.
    queued smallint NOT NULL DEFAULT 0 CHECK (queued BETWEEN 0 AND 2),
    result_code text CHECK (result_code IN ('repaid', 'ordered', 'given_up')),
    -- The payment that settled it. One payment settles one claim.
    paid_by uuid UNIQUE,
    statement bytea,
    closed_by text,
    closed_second text,
    closed_at timestamptz,
    cause_id uuid NOT NULL,
    CHECK (paid_by IS NULL OR (paid_by <> movement_id AND paid_by <> original_id)),
    -- Given up is the only end without a payment.
    CHECK (result_code IS NULL OR (result_code = 'given_up') = (paid_by IS NULL)),
    CHECK ((result_code IS NULL) = (closed_at IS NULL)
        AND (result_code IS NULL) = (closed_by IS NULL)
        AND (result_code IS NULL) = (closed_second IS NULL)
        AND (result_code IS NULL) = (statement IS NULL)),
    CHECK (closed_by <> closed_second));
CREATE INDEX receiver_claim_watched ON support.receiver_claim (opened_at, movement_id)
    WHERE queued < 2;
SELECT kit.keep('support.receiver_claim', 'passing');
REVOKE DELETE ON support.receiver_claim FROM support_write;

CREATE FUNCTION support.guard_receiver_claim() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.result_code IS NOT NULL OR NEW.queued <> 0 THEN
            RAISE EXCEPTION 'a claim begins open' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.movement_id, NEW.original_id, NEW.party_id, NEW.currency, NEW.amount, NEW.opened_at)
            IS DISTINCT FROM (OLD.movement_id, OLD.original_id, OLD.party_id, OLD.currency,
            OLD.amount, OLD.opened_at)
        OR (OLD.result_code IS NOT NULL AND (NEW.result_code, NEW.paid_by, NEW.statement,
                NEW.closed_by, NEW.closed_second, NEW.closed_at) IS DISTINCT FROM
                (OLD.result_code, OLD.paid_by, OLD.statement, OLD.closed_by, OLD.closed_second,
                OLD.closed_at))
        OR NEW.queued < OLD.queued THEN
        RAISE EXCEPTION 'a claim and its end stay' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON support.receiver_claim
    FOR EACH ROW EXECUTE FUNCTION support.guard_receiver_claim();

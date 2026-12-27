-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- network_debit (movement.md §15.2) under a mandate: the payee is that of the mandate, and one
-- debit of a network moves money once (PMT-081).

CREATE OR REPLACE FUNCTION movement.leaves(p_type text) RETURNS boolean
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE SET search_path = pg_catalog, pg_temp AS $$
    SELECT p_type IN ('bank_transfer_out', 'instant_out', 'bill_payment', 'airtime_purchase',
        'prepaid_purchase', 'remit_out', 'network_debit');
$$;

-- A mandate whose payee is an account outside. Only such a mandate carries a network_debit,
-- and it carries nothing else.
CREATE TABLE movement.mandate_payee (
    mandate_id uuid PRIMARY KEY REFERENCES movement.mandate (id),
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.mandate_payee', 'history');

CREATE TABLE movement.quote_debit (
    quote_id uuid PRIMARY KEY REFERENCES movement.quote (id),
    reference text NOT NULL CHECK (length(reference) BETWEEN 1 AND 100),
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.quote_debit', 'history');

-- Written by the guard of the movement only. A reference stays used, also when it failed.
CREATE TABLE movement.debit_used (
    reference text PRIMARY KEY,
    movement_id uuid NOT NULL UNIQUE REFERENCES movement.movement (id),
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.debit_used', 'history');

CREATE FUNCTION movement.guard_mandate_payee() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM movement.mandate AS d WHERE d.id = NEW.mandate_id
        AND d.owner = 'payments' AND d.destination_party = d.party AND d.state = 'waiting')
    THEN
        RAISE EXCEPTION 'not a mandate for a payee outside' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER a_guard BEFORE INSERT ON movement.mandate_payee
    FOR EACH ROW EXECUTE FUNCTION movement.guard_mandate_payee();
ALTER TABLE movement.mandate_payee ENABLE ALWAYS TRIGGER a_guard;

CREATE FUNCTION movement.guard_debit() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    payee boolean;
    paying text[] := '{authorised,dispatched,pending,completed}';
BEGIN
    SELECT EXISTS (SELECT FROM movement.quote_mandate AS l
        JOIN movement.mandate_payee AS p ON p.mandate_id = l.mandate_id
        WHERE l.quote_id = NEW.quote_id) INTO payee;
    IF payee IS DISTINCT FROM (NEW.movement_type = 'network_debit') THEN
        RAISE EXCEPTION 'a debit needs the mandate of its payee'
            USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.movement_type <> 'network_debit' OR NOT (NEW.state = ANY (paying)) THEN
        RETURN NEW;
    END IF;
    IF TG_OP = 'UPDATE' THEN
        IF OLD.state = ANY (paying) THEN
            RETURN NEW;
        END IF;
    END IF;
    IF NOT EXISTS (SELECT FROM movement.quote_mandate AS l
        JOIN movement.mandate AS d ON d.id = l.mandate_id
        WHERE l.quote_id = NEW.quote_id AND d.destination = NEW.destination
            AND d.party = NEW.party)
    THEN
        RAISE EXCEPTION 'not the payee of the mandate' USING ERRCODE = 'check_violation';
    END IF;
    -- A debit without its reference cannot be counted and stops at the key.
    INSERT INTO movement.debit_used (reference, movement_id, cause_id)
    VALUES ((SELECT q.reference FROM movement.quote_debit AS q WHERE q.quote_id = NEW.quote_id),
        NEW.id, NEW.cause_id);
    RETURN NEW;
END;
$$;
CREATE TRIGGER d_debit AFTER INSERT OR UPDATE ON movement.movement
    FOR EACH ROW EXECUTE FUNCTION movement.guard_debit();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER d_debit;

-- The structured reference of a payment (movement.md §2.1): it goes to the receiver and into
-- every event, so it holds no free text (MOV-092, MOV-093).
CREATE TABLE movement.quote_reference (
    quote_id uuid PRIMARY KEY REFERENCES movement.quote (id),
    reference text NOT NULL CHECK (reference ~ '^[A-Z0-9/-]{1,35}$'),
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.quote_reference', 'history');
CREATE INDEX quote_reference_text ON movement.quote_reference (reference);
CREATE INDEX quote_debit_text ON movement.quote_debit (reference);
CREATE INDEX incoming_network ON movement.incoming (lower(network_ref));

-- What is submitted keeps the reference that its quote had.
CREATE FUNCTION movement.guard_quote_reference() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM movement.quote AS q WHERE q.id = NEW.quote_id FOR UPDATE;
    IF EXISTS (SELECT FROM movement.movement AS m WHERE m.quote_id = NEW.quote_id) THEN
        RAISE EXCEPTION 'the quote is used' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER a_guard BEFORE INSERT ON movement.quote_reference
    FOR EACH ROW EXECUTE FUNCTION movement.guard_quote_reference();
ALTER TABLE movement.quote_reference ENABLE ALWAYS TRIGGER a_guard;

-- The person learns of every change of a mandate, whichever module asked for it: without its
-- event in the same transaction none becomes active or ends (MOV-058).
CREATE FUNCTION movement.mandate_subject(p_id uuid) RETURNS text
LANGUAGE sql IMMUTABLE STRICT SET search_path = pg_catalog, pg_temp AS $$
    SELECT 'mnd_' || string_agg(substr('0123456789abcdefghjkmnpqrstvwxyz',
            substring(b.bits FROM n * 5 + 1 FOR 5)::bit(5)::integer + 1, 1), '' ORDER BY n)
        FROM (SELECT B'00' || ('x' || replace(p_id::text, '-', ''))::bit(128) AS bits) AS b,
            generate_series(0, 25) AS n;
$$;

CREATE FUNCTION movement.guard_mandate_told() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM movement.kit_outbox AS o
        WHERE o.subject = movement.mandate_subject(NEW.id)
            AND o.kind = 'movement.mandateChanged.v1' AND o.cause_id = NEW.cause_id
            AND o.data::jsonb ->> 'state' = 'MOVEMENT_MANDATE_STATE_' || upper(NEW.state))
    THEN
        RAISE EXCEPTION 'a mandate changes only with its event'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NULL;
END;
$$;
CREATE CONSTRAINT TRIGGER z_told AFTER UPDATE ON movement.mandate
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (NEW.state <> OLD.state)
    EXECUTE FUNCTION movement.guard_mandate_told();
ALTER TABLE movement.mandate ENABLE ALWAYS TRIGGER z_told;

REVOKE INSERT, UPDATE, DELETE ON movement.debit_used FROM movement_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;

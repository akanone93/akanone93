-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A payment that waits for a trusted person (TRS-032): a hash of what it is, until when it
-- waits, and who confirmed it, once. The database holds that the payer is never the one who
-- confirms, that the confirming person is trusted now, and that nothing comes late.
CREATE TABLE trust.payment_wait (
    cause_id uuid NOT NULL,
    movement_id uuid PRIMARY KEY,
    party_id uuid NOT NULL,
    content bytea NOT NULL CHECK (octet_length(content) = 32),
    asked_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    until_at timestamptz NOT NULL,
    confirmed_by uuid,
    relation_id uuid REFERENCES trust.trusted_person,
    approval_id uuid,
    confirmed_at timestamptz,
    -- A hash of the payee: after a decline the next 24 hours to it are confirmed again.
    payee bytea NOT NULL CHECK (octet_length(payee) = 32),
    declined_by uuid,
    declined_at timestamptz,
    decline_note bytea,
    CHECK ((declined_by IS NULL) = (declined_at IS NULL)),
    CHECK (declined_by IS DISTINCT FROM party_id),
    CHECK (declined_by IS NULL OR confirmed_by IS NULL),
    CHECK (until_at > asked_at AND until_at <= asked_at + interval '72 hours'),
    CHECK (num_nonnulls(confirmed_by, relation_id, approval_id, confirmed_at) IN (0, 4)),
    CHECK (confirmed_by IS DISTINCT FROM party_id),
    CHECK (confirmed_at <= until_at));
CREATE INDEX payment_declined ON trust.payment_wait (party_id, payee, declined_at)
    WHERE declined_at IS NOT NULL;
SELECT kit.keep('trust.payment_wait', 'state');

CREATE FUNCTION trust.guard_payment_wait() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.confirmed_by IS NOT NULL OR NEW.declined_by IS NOT NULL
            OR NEW.asked_at <> transaction_timestamp() THEN
            RAISE EXCEPTION 'a payment begins to wait unconfirmed' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.confirmed_by IS NOT NULL OR OLD.declined_by IS NOT NULL
        OR (NEW.movement_id, NEW.party_id, NEW.content, NEW.payee, NEW.asked_at, NEW.until_at)
        IS DISTINCT FROM (OLD.movement_id, OLD.party_id, OLD.content, OLD.payee, OLD.asked_at,
            OLD.until_at) THEN
        RAISE EXCEPTION 'what waits and a confirmation do not change' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.confirmed_by IS NOT NULL AND (NEW.confirmed_at <> transaction_timestamp()
        OR NOT EXISTS (SELECT 1 FROM trust.trusted_person AS t
            WHERE t.relation_id = NEW.relation_id AND t.party_id = NEW.party_id
                AND t.trusted_party_id = NEW.confirmed_by
                AND t.state IN ('active', 'leaving'))) THEN
        RAISE EXCEPTION 'only a trusted person of the payer confirms, in time'
            USING ERRCODE = 'WC003';
    END IF;
    IF NEW.declined_by IS NOT NULL AND (NEW.declined_at <> transaction_timestamp()
        OR NEW.declined_at > OLD.until_at
        OR NOT EXISTS (SELECT 1 FROM trust.trusted_person AS t
            WHERE t.party_id = NEW.party_id AND t.trusted_party_id = NEW.declined_by
                AND t.state IN ('active', 'leaving'))) THEN
        RAISE EXCEPTION 'only a trusted person of the payer declines, in time'
            USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_payment_wait BEFORE INSERT OR UPDATE ON trust.payment_wait
    FOR EACH ROW EXECUTE FUNCTION trust.guard_payment_wait();

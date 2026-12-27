-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Direct debits (PMT-080 to PMT-085): what protects money stands here.
CREATE TABLE payment.debit_choice (
    cause_id uuid NOT NULL,
    party_id text PRIMARY KEY CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    mode text NOT NULL CHECK (mode IN ('all', 'named_only', 'off')),
    approval_id text
);
SELECT kit.keep('payment.debit_choice', 'state');

CREATE TABLE payment.debit_payee (
    cause_id uuid NOT NULL,
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    payee_hash bytea NOT NULL CHECK (octet_length(payee_hash) = 32),
    name_hash bytea NOT NULL CHECK (octet_length(name_hash) = 32),
    name_ref text NOT NULL CHECK (name_ref ~ '^nte_'),
    mandate_ref text NOT NULL CHECK (length(mandate_ref) BETWEEN 1 AND 64),
    mandate_id text NOT NULL UNIQUE CHECK (mandate_id ~ '^mnd_[0-9a-z]{26}$'),
    state text NOT NULL CHECK (state IN ('asked', 'allowed', 'blocked')),
    most bigint NOT NULL CHECK (most > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    rhythm text NOT NULL CHECK (rhythm IN ('day', 'week', 'month', 'year')),
    ends date,
    approval_id text UNIQUE,
    PRIMARY KEY (party_id, payee_hash)
);
SELECT kit.keep('payment.debit_payee', 'state');
CREATE INDEX debit_payee_name ON payment.debit_payee (party_id, name_hash);

CREATE TABLE payment.debit (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    party_id text NOT NULL,
    payee_hash bytea NOT NULL,
    external_ref text NOT NULL UNIQUE CHECK (length(external_ref) BETWEEN 1 AND 64),
    content bytea NOT NULL CHECK (octet_length(content) = 32),
    mandate_ref text NOT NULL CHECK (length(mandate_ref) BETWEEN 1 AND 64),
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    day date NOT NULL,
    state text NOT NULL DEFAULT 'announced'
        CHECK (state IN ('announced', 'executed', 'refused', 'given_back')),
    class text CHECK (class IN ('mandate', 'debit')),
    mandate_id text,
    cap bigint,
    sent boolean NOT NULL DEFAULT false,
    reason text,
    movement_id text,
    reclaim_until date,
    claimed_on date,
    returned_by text CHECK (returned_by IN ('customer', 'network')),
    return_movement_id text,
    told_coming boolean NOT NULL DEFAULT false,
    told_missing boolean NOT NULL DEFAULT false,
    told_end boolean NOT NULL DEFAULT false,
    FOREIGN KEY (party_id, payee_hash) REFERENCES payment.debit_payee (party_id, payee_hash),
    CHECK (NOT sent OR class IS NOT NULL),
    CHECK (state NOT IN ('executed', 'given_back') OR (sent AND movement_id IS NOT NULL
        AND reclaim_until IS NOT NULL)),
    CHECK (claimed_on IS NULL OR claimed_on <= reclaim_until),
    CHECK (state <> 'given_back' OR returned_by IS NOT NULL),
    CHECK (returned_by IS DISTINCT FROM 'customer'
        OR (claimed_on IS NOT NULL AND return_movement_id IS NOT NULL)),
    CHECK (returned_by IS DISTINCT FROM 'network'
        OR (claimed_on IS NULL AND return_movement_id IS NULL))
);
SELECT kit.keep('payment.debit', 'state');
CREATE INDEX debit_party ON payment.debit (party_id, id);
CREATE INDEX debit_announced ON payment.debit (day) WHERE state = 'announced';
CREATE INDEX debit_untold ON payment.debit (day)
    WHERE state IN ('executed', 'refused') AND NOT told_end;
CREATE INDEX debit_claimed ON payment.debit (day)
    WHERE state = 'executed' AND claimed_on IS NOT NULL;

-- Why a debit may not be sent to the books; null when it may. The guard and the module ask it.
CREATE FUNCTION payment.debit_reason(d_id uuid, d_class text, d_cap bigint) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE
        WHEN p.state = 'blocked' OR EXISTS (SELECT 1 FROM payment.debit_payee o
            WHERE o.party_id = d.party_id AND o.name_hash = p.name_hash AND o.state = 'blocked')
            THEN 'blocked'
        WHEN c.mode = 'off' THEN 'off'
        WHEN d_class = 'mandate' AND p.state <> 'allowed' THEN 'no_mandate'
        WHEN d_class = 'mandate' AND d.mandate_ref <> p.mandate_ref THEN 'number'
        WHEN d_class = 'mandate' AND (d.currency <> p.currency OR d.amount > p.most) THEN 'above'
        WHEN d_class = 'mandate' AND d.day > p.ends THEN 'ended'
        WHEN d_class = 'mandate' AND EXISTS (SELECT 1 FROM payment.debit o
            WHERE o.party_id = d.party_id AND o.mandate_id = p.mandate_id AND o.id <> d.id
                AND o.sent AND o.state <> 'refused'
                AND date_trunc(p.rhythm, o.day::timestamp) = date_trunc(p.rhythm, d.day::timestamp))
            THEN 'rhythm'
        WHEN d_class = 'debit' AND (p.state <> 'asked' OR c.mode = 'named_only')
            THEN 'no_mandate'
        WHEN d_class = 'debit' AND (d_cap IS NULL OR d.amount + (SELECT coalesce(sum(o.amount), 0)
            FROM payment.debit o
            WHERE o.party_id = d.party_id AND o.day = d.day AND o.class = 'debit' AND o.id <> d.id
                AND o.sent AND o.state <> 'refused' AND o.currency = d.currency) > d_cap)
            THEN 'above'
    END
    FROM payment.debit d
    JOIN payment.debit_payee p ON p.party_id = d.party_id AND p.payee_hash = d.payee_hash
    LEFT JOIN payment.debit_choice c ON c.party_id = d.party_id
    WHERE d.id = d_id
$$;
GRANT EXECUTE ON FUNCTION payment.debit_reason(uuid, text, bigint) TO payment_read, payment_write;

CREATE FUNCTION payment.guard_debit() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    why text;
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'announced' OR NEW.sent OR NEW.claimed_on IS NOT NULL
            OR NEW.movement_id IS NOT NULL THEN
            RAISE EXCEPTION 'a debit begins as announced' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.party_id, NEW.payee_hash, NEW.external_ref, NEW.content, NEW.mandate_ref,
            NEW.amount, NEW.currency, NEW.day)
        IS DISTINCT FROM (OLD.id, OLD.party_id, OLD.payee_hash, OLD.external_ref, OLD.content,
            OLD.mandate_ref, OLD.amount, OLD.currency, OLD.day)
        OR (OLD.sent AND (NOT NEW.sent OR (NEW.class, NEW.mandate_id, NEW.cap)
            IS DISTINCT FROM (OLD.class, OLD.mandate_id, OLD.cap)))
        OR (OLD.movement_id IS NOT NULL AND NEW.movement_id IS DISTINCT FROM OLD.movement_id)
        OR (OLD.reclaim_until IS NOT NULL
            AND NEW.reclaim_until IS DISTINCT FROM OLD.reclaim_until)
        OR (OLD.claimed_on IS NOT NULL AND NEW.claimed_on IS DISTINCT FROM OLD.claimed_on)
        OR (OLD.returned_by IS NOT NULL AND NEW.returned_by IS DISTINCT FROM OLD.returned_by)
        OR NOT (NEW.state = OLD.state
            OR (OLD.state = 'announced' AND NEW.state IN ('executed', 'refused'))
            OR (OLD.state = 'executed' AND NEW.state = 'given_back'))
    THEN
        RAISE EXCEPTION 'a debit does not change like this' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.sent AND NOT OLD.sent THEN
        -- The block, the choice and the sums of the day hold still while this is decided.
        PERFORM pg_advisory_xact_lock(hashtextextended(NEW.party_id, 219));
        PERFORM 1 FROM payment.debit_payee p
            WHERE p.party_id = NEW.party_id AND p.payee_hash = NEW.payee_hash FOR SHARE;
        PERFORM 1 FROM payment.debit_choice c WHERE c.party_id = NEW.party_id FOR SHARE;
        why := payment.debit_reason(NEW.id, NEW.class, NEW.cap);
        IF OLD.state <> 'announced' OR why IS NOT NULL OR (NEW.class = 'mandate' AND NOT EXISTS (
            SELECT 1 FROM payment.debit_payee p WHERE p.party_id = NEW.party_id
                AND p.payee_hash = NEW.payee_hash AND p.mandate_id = NEW.mandate_id)) THEN
            RAISE EXCEPTION 'this debit may not be sent' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_debit BEFORE INSERT OR UPDATE ON payment.debit
    FOR EACH ROW EXECUTE FUNCTION payment.guard_debit();

-- Allowing needs an approval that was not used here before; blocking never needs one.
CREATE FUNCTION payment.guard_debit_payee() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    fresh boolean;
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state = 'allowed' OR NEW.approval_id IS NOT NULL THEN
            RAISE EXCEPTION 'a payee is allowed by its person' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    fresh := NEW.approval_id IS DISTINCT FROM OLD.approval_id AND EXISTS (
        SELECT 1 FROM payment.used_approval u WHERE u.approval_id = NEW.approval_id);
    IF (NEW.party_id, NEW.payee_hash, NEW.name_hash, NEW.mandate_ref, NEW.most, NEW.currency,
            NEW.rhythm, NEW.ends)
        IS DISTINCT FROM (OLD.party_id, OLD.payee_hash, OLD.name_hash, OLD.mandate_ref, OLD.most,
            OLD.currency, OLD.rhythm, OLD.ends)
        OR (NEW.state = 'allowed' AND OLD.state <> 'allowed'
            AND NOT (OLD.state = 'asked' AND fresh AND NEW.mandate_id = OLD.mandate_id))
        OR (NEW.state = 'asked' AND OLD.state <> 'asked'
            AND NOT (OLD.state = 'blocked' AND fresh AND NEW.mandate_id <> OLD.mandate_id))
        OR (NEW.state = OLD.state AND (NEW.mandate_id, NEW.approval_id)
            IS DISTINCT FROM (OLD.mandate_id, OLD.approval_id))
    THEN
        RAISE EXCEPTION 'a payee does not change like this' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'blocked' AND OLD.state = 'allowed' THEN
        INSERT INTO payment.ended_mandate (mandate_id)
        VALUES (OLD.mandate_id) ON CONFLICT (mandate_id) DO NOTHING;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_debit_payee BEFORE INSERT OR UPDATE ON payment.debit_payee
    FOR EACH ROW EXECUTE FUNCTION payment.guard_debit_payee();

CREATE FUNCTION payment.guard_debit_choice() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    ranks CONSTANT text[] := ARRAY['all', 'named_only', 'off'];
BEGIN
    IF TG_OP = 'UPDATE' AND (NEW.party_id <> OLD.party_id
        OR (array_position(ranks, NEW.mode) < array_position(ranks, OLD.mode)
            AND NOT (NEW.approval_id IS DISTINCT FROM OLD.approval_id AND EXISTS (
                SELECT 1 FROM payment.used_approval u
                WHERE u.approval_id = NEW.approval_id)))) THEN
        RAISE EXCEPTION 'allowing again needs an approval' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_debit_choice BEFORE INSERT OR UPDATE ON payment.debit_choice
    FOR EACH ROW EXECUTE FUNCTION payment.guard_debit_choice();

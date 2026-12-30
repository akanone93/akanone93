-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Adjustments (OPS-060 to 069). What is signed cannot change; the rules of who signs, how
-- often and after which own entry of the amount stand here.
CREATE FUNCTION operations.balanced(
    p_accounts text[], p_debits boolean[], p_amounts bigint[], p_total bigint
) RETURNS boolean
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT cardinality(p_accounts) BETWEEN 2 AND 20
        AND cardinality(p_accounts) = cardinality(p_debits)
        AND cardinality(p_accounts) = cardinality(p_amounts)
        AND bool_and(l.amount > 0)
        AND coalesce(sum(l.amount) FILTER (WHERE l.debit), 0) = p_total
        AND coalesce(sum(l.amount) FILTER (WHERE NOT l.debit), 0) = p_total
    FROM unnest(p_debits, p_amounts) AS l (debit, amount);
$$;

CREATE TABLE operations.adjustment (
    id uuid PRIMARY KEY,
    preparer text NOT NULL,
    reason_code text NOT NULL CHECK (reason_code IN
        ('compensation', 'correction', 'difference', 'write_off', 'funding', 'proof_repair')),
    case_id text NOT NULL CHECK (case_id <> ''),
    evidence text[] NOT NULL CHECK (cardinality(evidence) BETWEEN 1 AND 20),
    currency text NOT NULL CHECK (length(currency) = 3),
    amount bigint NOT NULL CHECK (amount > 0),
    limit_amount bigint NOT NULL CHECK (limit_amount >= 0),
    step_amount bigint NOT NULL CHECK (step_amount >= 0),
    class smallint NOT NULL CHECK (class IN (2, 3)),
    accounts text[] NOT NULL,
    debits boolean[] NOT NULL,
    amounts bigint[] NOT NULL,
    before bigint[] NOT NULL,
    after bigint[] NOT NULL,
    parties text[] NOT NULL,
    change_id text NOT NULL,
    preview_hash bytea NOT NULL CHECK (length(preview_hash) = 32),
    state text NOT NULL DEFAULT 'prepared' CHECK (state IN ('prepared', 'second_approved',
        'approved', 'posted', 'failed', 'rejected', 'expired', 'withdrawn')),
    high boolean NOT NULL,
    first_approver text,
    second_approver text,
    ended_by text,
    movement_id text,
    created_at timestamptz NOT NULL,
    expires_at timestamptz NOT NULL,
    ended_at timestamptz,
    cause_id uuid NOT NULL,
    CHECK (operations.balanced(accounts, debits, amounts, amount)),
    CHECK (first_approver <> preparer),
    CHECK (second_approver <> preparer AND second_approver <> first_approver),
    CHECK (state NOT IN ('approved', 'posted', 'failed')
        OR (first_approver IS NOT NULL AND (NOT high OR second_approver IS NOT NULL))),
    CHECK ((movement_id IS NOT NULL) = (state = 'posted'))
);
CREATE INDEX adjustment_window ON operations.adjustment (currency, created_at);
CREATE INDEX adjustment_state ON operations.adjustment (state, id);
CREATE INDEX adjustment_created ON operations.adjustment (created_at);
CREATE INDEX adjustment_ended ON operations.adjustment (ended_at);
SELECT kit.keep('operations.adjustment', 'state');

-- The own entries of the amount (OPS-069): only added. The database compares.
CREATE TABLE operations.amount_entry (
    id uuid PRIMARY KEY,
    adjustment_id uuid NOT NULL REFERENCES operations.adjustment (id),
    person_id text NOT NULL,
    currency text NOT NULL,
    amount bigint NOT NULL,
    tries_max integer NOT NULL CHECK (tries_max BETWEEN 1 AND 5),
    equal boolean NOT NULL,
    cause_id uuid NOT NULL
);
CREATE INDEX amount_entry_person ON operations.amount_entry (adjustment_id, person_id);
SELECT kit.keep('operations.amount_entry', 'history');

CREATE FUNCTION operations.guard_amount_entry() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7386, hashtext(NEW.adjustment_id::text || NEW.person_id));
    IF (SELECT count(*) FROM operations.amount_entry AS e
        WHERE e.adjustment_id = NEW.adjustment_id AND e.person_id = NEW.person_id)
        >= NEW.tries_max THEN
        RETURN NULL;
    END IF;
    NEW.equal := EXISTS (SELECT FROM operations.adjustment AS a
        WHERE a.id = NEW.adjustment_id AND a.amount = NEW.amount AND a.currency = NEW.currency);
    RETURN NEW;
END $$;
CREATE TRIGGER guard_amount_entry BEFORE INSERT ON operations.amount_entry
    FOR EACH ROW EXECUTE FUNCTION operations.guard_amount_entry();

-- What an adjustment counts together with: all of the last day that have the same preparer,
-- case or customer, or without a customer the same account. So parts do not stay below a
-- limit that the whole is above.
CREATE FUNCTION operations.adjustment_window(
    p_id uuid, p_currency text, p_amount bigint, p_preparer text, p_case text,
    p_accounts text[], p_parties text[]
) RETURNS bigint
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT least(p_amount::numeric + coalesce(sum(a.amount), 0), 9223372036854775807)::bigint
    FROM operations.adjustment AS a
    WHERE a.id <> p_id AND a.currency = p_currency
      AND a.state NOT IN ('rejected', 'withdrawn', 'expired', 'failed')
      AND a.created_at > transaction_timestamp() - interval '24 hours'
      AND (a.preparer = p_preparer OR a.case_id = p_case OR a.parties && p_parties
          OR (cardinality(p_parties) = 0 AND a.accounts && p_accounts));
$$;

-- One person, or relatives: a declared link of one to the other's record, to a shared
-- record, or to a customer of the lines.
CREATE FUNCTION operations.related(p_person text, p_other text, p_parties text[])
RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT p_person = p_other
        OR EXISTS (SELECT FROM operations.staff_link AS l
            WHERE l.person_id = p_person AND l.party_id = ANY (p_parties)
              AND (l.until_at IS NULL OR l.until_at > transaction_timestamp()))
        OR EXISTS (SELECT FROM operations.staff_link AS l
            JOIN operations.staff_link AS o ON o.party_id = l.party_id
            WHERE l.person_id = p_person AND o.person_id = p_other);
$$;
GRANT EXECUTE ON FUNCTION operations.balanced(text[], boolean[], bigint[], bigint),
    operations.adjustment_window(uuid, text, bigint, text, text, text[], text[]),
    operations.related(text, text, text[]) TO operations_write, operations_read;

CREATE FUNCTION operations.guard_adjustment() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    total bigint;
    signer text;
BEGIN
    PERFORM pg_advisory_xact_lock(7385, hashtext(NEW.currency));
    total := operations.adjustment_window(NEW.id, NEW.currency, NEW.amount, NEW.preparer,
        NEW.case_id, NEW.accounts, NEW.parties);
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'prepared' OR NEW.first_approver IS NOT NULL
            OR NEW.second_approver IS NOT NULL THEN
            RAISE EXCEPTION 'an adjustment begins prepared' USING ERRCODE = 'WC003';
        END IF;
        NEW.created_at := transaction_timestamp();
        NEW.high := NEW.reason_code = 'proof_repair' OR total > NEW.limit_amount;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.preparer, NEW.reason_code, NEW.case_id, NEW.evidence, NEW.currency,
            NEW.amount, NEW.limit_amount, NEW.step_amount, NEW.class, NEW.accounts, NEW.debits,
            NEW.amounts, NEW.before, NEW.after, NEW.parties, NEW.change_id, NEW.preview_hash,
            NEW.created_at, NEW.expires_at)
        IS DISTINCT FROM (OLD.id, OLD.preparer, OLD.reason_code, OLD.case_id, OLD.evidence,
            OLD.currency, OLD.amount, OLD.limit_amount, OLD.step_amount, OLD.class,
            OLD.accounts, OLD.debits, OLD.amounts, OLD.before, OLD.after, OLD.parties,
            OLD.change_id, OLD.preview_hash, OLD.created_at, OLD.expires_at)
        OR (OLD.first_approver IS NOT NULL
            AND NEW.first_approver IS DISTINCT FROM OLD.first_approver)
        OR (OLD.second_approver IS NOT NULL
            AND NEW.second_approver IS DISTINCT FROM OLD.second_approver)
        OR (OLD.state, NEW.state) NOT IN (('prepared', 'approved'), ('prepared', 'rejected'),
            ('prepared', 'expired'), ('prepared', 'withdrawn'),
            ('second_approved', 'approved'), ('second_approved', 'rejected'),
            ('second_approved', 'expired'), ('approved', 'posted'), ('approved', 'failed'))
    THEN
        RAISE EXCEPTION 'the adjustment cannot change so' USING ERRCODE = 'WC003';
    END IF;
    NEW.high := OLD.high;
    IF NEW.state = 'approved' THEN
        signer := CASE OLD.state WHEN 'prepared' THEN NEW.first_approver
            ELSE NEW.second_approver END;
        NEW.high := OLD.high OR total > OLD.limit_amount;
        IF signer IS NULL OR transaction_timestamp() > OLD.expires_at
            OR (OLD.class = 2 AND total > OLD.step_amount)
            OR operations.related(signer, OLD.preparer, OLD.parties)
            OR operations.related(signer, coalesce(OLD.first_approver, ''), OLD.parties)
            OR NOT EXISTS (SELECT FROM operations.amount_entry AS e
                WHERE e.adjustment_id = OLD.id AND e.person_id = signer AND e.equal)
        THEN
            RAISE EXCEPTION 'this signature does not count' USING ERRCODE = 'WC003';
        END IF;
        IF OLD.state = 'prepared' AND NEW.high THEN
            NEW.state := 'second_approved';
        END IF;
    ELSIF NEW.state IN ('posted', 'failed', 'rejected', 'expired', 'withdrawn') THEN
        NEW.ended_at := transaction_timestamp();
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_adjustment BEFORE INSERT OR UPDATE ON operations.adjustment
    FOR EACH ROW EXECUTE FUNCTION operations.guard_adjustment();

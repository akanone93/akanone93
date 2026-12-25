-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A call answered with "no decision" may be repeated with its key: nothing was stored, or
-- what was stored is the first answer (RSK-005).
CREATE OR REPLACE FUNCTION risk.take_key(
    p_caller text, p_operation text, p_key uuid, p_content text,
    OUT outcome text, OUT first_answer text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found risk.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7371, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM risk.request AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content = p_content THEN 'SAME' ELSE 'KEY_REUSED' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END;
$$;
DROP FUNCTION risk.expire_key(text, text, uuid);
DROP TABLE risk.expired_key;

-- What a later release must know of a held act.
ALTER TABLE risk.decision ADD COLUMN amount bigint CHECK (amount >= 0);
ALTER TABLE risk.decision ADD COLUMN payee text;
ALTER TABLE risk.decision ADD COLUMN staff text;
ALTER TABLE risk.decision ADD COLUMN held text[] NOT NULL DEFAULT '{}';
ALTER TABLE risk.decision ADD COLUMN incoming boolean NOT NULL DEFAULT false;

-- A member of staff, their own party and the parties of their relations (RSK-092).
CREATE TABLE risk.staff_link (
    cause_id uuid NOT NULL,
    staff text PRIMARY KEY CHECK (staff LIKE 'stf\_%'),
    own_party text NOT NULL,
    related text[] NOT NULL DEFAULT '{}'
);
SELECT kit.keep('risk.staff_link', 'state');

CREATE FUNCTION risk.conflicted(p_staff text, p_parties text[]) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT 1 FROM risk.staff_link AS l WHERE l.staff = p_staff
        AND (l.own_party = ANY(p_parties) OR l.related && p_parties));
$$;

-- What a case concerns and what a release of it asks for.
ALTER TABLE risk.case_file ADD COLUMN parties text[] NOT NULL DEFAULT '{}';
ALTER TABLE risk.case_file ADD COLUMN amount bigint;
ALTER TABLE risk.case_file ADD COLUMN release_limit bigint CHECK (release_limit >= 0);
ALTER TABLE risk.case_file ADD COLUMN payee text;
ALTER TABLE risk.case_file ADD COLUMN prepared_by text;
ALTER TABLE risk.case_file ADD COLUMN covered text[] NOT NULL DEFAULT '{}';
ALTER TABLE risk.case_file ADD COLUMN stays boolean NOT NULL DEFAULT false;
CREATE INDEX case_released ON risk.case_file (subject, at)
    WHERE kind = 'held_movement' AND result = 'release';

DROP TRIGGER guard ON risk.case_file;

-- A case begins open and ends once. Who decides it is neither concerned nor the preparer;
-- what two persons must decide is not decided by one (RSK-092, RSK-093, RSK-097).
CREATE OR REPLACE FUNCTION risk.guard_case() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held risk.decision;
    alone boolean;
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'open' OR NEW.result IS NOT NULL OR NEW.decided_by IS NOT NULL
            OR NEW.proposed_by IS NOT NULL OR NEW.assigned_to IS NOT NULL THEN
            RAISE EXCEPTION 'a case begins open' USING ERRCODE = 'WC003';
        END IF;
        NEW.amount := NULL;
        NEW.payee := NULL;
        NEW.prepared_by := NULL;
        NEW.covered := '{}';
        NEW.stays := false;
        IF NEW.kind = 'held_movement' THEN
            -- Taken from the stored decision, which is only ever added.
            SELECT d.* INTO held FROM risk.decision AS d
            WHERE d.subject = NEW.subject AND d.decision = 'hold' ORDER BY d.at DESC LIMIT 1;
            IF FOUND THEN
                NEW.amount := held.amount;
                NEW.payee := held.payee;
                NEW.prepared_by := held.staff;
                NEW.covered := held.held;
                NEW.stays := held.incoming AND 'SCREENING_UNCLEAR' = ANY(held.held);
                NEW.party := held.party;
                NEW.parties := NEW.parties
                    || array_remove(ARRAY[held.party, held.payee], NULL);
            END IF;
        ELSE
            NEW.release_limit := NULL;
        END IF;
        IF NEW.party IS NOT NULL THEN
            NEW.parties := NEW.parties || NEW.party;
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.state = 'decided'
        OR (NEW.id, NEW.kind, NEW.subject, NEW.party, NEW.amount, NEW.payee, NEW.prepared_by,
                NEW.covered, NEW.stays, NEW.at)
            IS DISTINCT FROM (OLD.id, OLD.kind, OLD.subject, OLD.party, OLD.amount, OLD.payee,
                OLD.prepared_by, OLD.covered, OLD.stays, OLD.at)
        OR NOT NEW.parties @> OLD.parties
        OR NEW.release_limit IS NOT NULL
            AND (OLD.release_limit IS NULL OR NEW.release_limit > OLD.release_limit)
    THEN
        RAISE EXCEPTION 'a decided case stays' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.assigned_to IS DISTINCT FROM OLD.assigned_to
        AND risk.conflicted(NEW.assigned_to, NEW.parties)
        OR NEW.proposed_by IS DISTINCT FROM OLD.proposed_by
            AND (risk.conflicted(NEW.proposed_by, NEW.parties)
                OR NEW.proposed_by IS NOT DISTINCT FROM NEW.prepared_by
                    AND NEW.proposed_by IS NOT NULL)
    THEN
        RAISE EXCEPTION 'conflict of interest' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> 'decided' THEN
        RETURN NEW;
    END IF;
    IF NEW.decided_by = 'system' THEN
        IF NOT (NEW.kind = 'screening' AND NEW.result = 'no_match' AND NOT NEW.remember
            OR NEW.kind = 'held_movement' AND NEW.result = 'reject' AND NOT NEW.stays
                AND NEW.due_at <= transaction_timestamp()
            -- Without a person only where the screening was the one reason: in the case
            -- and in the latest hold, without a rule (RSK-063).
            OR NEW.kind = 'held_movement' AND NEW.result = 'release'
                AND NEW.covered = ARRAY['SCREENING_UNCLEAR']
                AND coalesce((SELECT d.held = ARRAY['SCREENING_UNCLEAR']
                        AND cardinality(d.rules) = 0
                    FROM risk.decision AS d WHERE d.subject = NEW.subject AND d.decision = 'hold'
                    ORDER BY d.at DESC LIMIT 1), false)
                AND EXISTS (SELECT 1 FROM risk.screening AS s
                    WHERE s.movement = NEW.subject AND s.state = 'clear')
                AND NOT EXISTS (SELECT 1 FROM risk.screening AS s WHERE s.movement = NEW.subject
                    AND s.state IN ('requested', 'unclear', 'match'))) THEN
            RAISE EXCEPTION 'time and screening decide only what they may' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    alone := NEW.proposed_by IS NULL OR NEW.proposed_by = NEW.decided_by;
    IF NEW.decided_by NOT LIKE 'stf\_%'
        OR risk.conflicted(NEW.decided_by, NEW.parties)
        OR risk.conflicted(NEW.proposed_by, NEW.parties)
        OR NEW.decided_by IS NOT DISTINCT FROM NEW.prepared_by
        OR NEW.assigned_to IS DISTINCT FROM coalesce(NEW.proposed_by, NEW.decided_by)
        OR alone AND (cardinality(NEW.measures) > 0
            OR NEW.kind = 'customer_report' AND NEW.result = 'confirmed'
            -- Without a readable amount and limit nobody releases alone.
            OR NEW.kind = 'held_movement' AND NEW.result = 'release'
                AND (NEW.amount IS NULL OR NEW.release_limit IS NULL
                    OR NEW.amount > NEW.release_limit))
        OR NEW.kind = 'held_movement' AND NEW.result = 'release' AND NOT NEW.stays
            AND NEW.due_at <= transaction_timestamp()
    THEN
        RAISE EXCEPTION 'this case is not decided so' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON risk.case_file
    FOR EACH ROW EXECUTE FUNCTION risk.guard_case();

GRANT EXECUTE ON FUNCTION risk.conflicted(text, text[]) TO risk_write, risk_read;

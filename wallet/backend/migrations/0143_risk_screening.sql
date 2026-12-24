-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The newest version of each list of the provider; only newer ones are taken.
CREATE TABLE risk.list_state (
    cause_id uuid NOT NULL,
    list text PRIMARY KEY,
    version text NOT NULL CHECK (version <> ''),
    published_at timestamptz NOT NULL,
    CHECK (published_at <= transaction_timestamp() + interval '5 minutes')
);
SELECT kit.keep('risk.list_state', 'state');

CREATE FUNCTION risk.guard_list_state() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.list <> OLD.list OR NEW.published_at <= OLD.published_at THEN
        RAISE EXCEPTION 'a list only becomes newer' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON risk.list_state
    FOR EACH ROW EXECUTE FUNCTION risk.guard_list_state();

CREATE TABLE risk.screening (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    subject text NOT NULL CHECK (subject <> ''),
    cause text NOT NULL,
    movement text,
    state text NOT NULL CHECK (state IN ('requested', 'clear', 'unclear', 'no_match', 'match')),
    list_versions text[] NOT NULL DEFAULT '{}',
    hits text NOT NULL DEFAULT '[]',
    at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
CREATE INDEX screening_subject ON risk.screening (subject, at DESC);
CREATE INDEX screening_movement ON risk.screening (movement) WHERE movement IS NOT NULL;
SELECT kit.keep('risk.screening', 'state');

-- The states of risk.md 3.3. What staff say needs a case that two persons decided.
CREATE FUNCTION risk.guard_screening() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state NOT IN ('requested', 'clear', 'unclear') THEN
            RAISE EXCEPTION 'a screening is not born decided' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (NEW.id, NEW.subject, NEW.cause, NEW.movement)
            IS DISTINCT FROM (OLD.id, OLD.subject, OLD.cause, OLD.movement)
        OR NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
            ('requested', 'clear'), ('requested', 'unclear'), ('unclear', 'clear'),
            ('unclear', 'no_match'), ('unclear', 'match'))
        OR NEW.state IN ('no_match', 'match') AND NEW.state <> OLD.state AND NOT EXISTS (
            SELECT 1 FROM risk.case_file AS c WHERE c.kind = 'screening'
                AND c.subject = NEW.id::text AND c.result = NEW.state
                AND c.state = 'decided')
    THEN
        RAISE EXCEPTION 'change of a screening not allowed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TABLE risk.case_file (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN
        ('held_movement', 'screening', 'fraud', 'aml', 'insider', 'rating')),
    subject text NOT NULL,
    party text,
    state text NOT NULL DEFAULT 'open'
        CHECK (state IN ('open', 'assigned', 'proposed', 'decided')),
    assigned_to text,
    proposed_by text,
    decided_by text,
    result text,
    measures text[] NOT NULL DEFAULT '{}',
    reason_code text,
    note_ref text,
    evidence text[] NOT NULL DEFAULT '{}',
    way text CHECK (way IN ('go_on', 'hold_each_payment', 'restrict_party')),
    remember boolean NOT NULL DEFAULT false,
    revision integer NOT NULL DEFAULT 1,
    due_at timestamptz NOT NULL,
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    CHECK (state <> 'decided' OR (result IS NOT NULL AND decided_by IS NOT NULL)),
    -- RSK-082, RSK-065, 4.6: what two persons must say.
    CHECK (state <> 'decided'
        OR NOT (result IN ('match', 'suspicion', 'accepted', 'not_accepted') OR remember
            OR kind = 'insider')
        OR (proposed_by IS NOT NULL AND proposed_by <> decided_by)),
    CHECK (kind <> 'aml' OR state <> 'decided'
        OR (note_ref IS NOT NULL AND cardinality(evidence) > 0)),
    CHECK (result IS DISTINCT FROM 'suspicion' OR way IS NOT NULL)
);
CREATE INDEX case_subject ON risk.case_file (subject, kind);
CREATE UNIQUE INDEX case_open ON risk.case_file (subject, kind) WHERE state <> 'decided';
CREATE INDEX case_party ON risk.case_file (party, kind);
SELECT kit.keep('risk.case_file', 'state');

CREATE FUNCTION risk.guard_case() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.state = 'decided'
        OR (NEW.id, NEW.kind, NEW.subject, NEW.party) IS DISTINCT FROM
            (OLD.id, OLD.kind, OLD.subject, OLD.party)
    THEN
        RAISE EXCEPTION 'a decided case stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON risk.case_file
    FOR EACH ROW EXECUTE FUNCTION risk.guard_case();

CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON risk.screening
    FOR EACH ROW EXECUTE FUNCTION risk.guard_screening();

-- A false match, for one person and one entry, approved by two (RSK-065).
CREATE TABLE risk.clearance (
    cause_id uuid NOT NULL,
    subject text NOT NULL, list text NOT NULL, entry text NOT NULL,
    entry_fingerprint text NOT NULL,
    person_fingerprint text NOT NULL,
    first_staff text NOT NULL, second_staff text NOT NULL,
    valid_until timestamptz NOT NULL,
    PRIMARY KEY (subject, list, entry, entry_fingerprint, person_fingerprint, valid_until),
    CHECK (first_staff <> second_staff),
    CHECK (valid_until <= transaction_timestamp() + interval '1095 days')
);
SELECT kit.keep('risk.clearance', 'history');

CREATE TABLE risk.rating (
    cause_id uuid NOT NULL,
    party text PRIMARY KEY,
    rating text NOT NULL CHECK (rating IN ('low', 'medium', 'high', 'prohibited')),
    state text NOT NULL CHECK (state IN ('current', 'awaiting_acceptance')),
    points integer NOT NULL CHECK (points BETWEEN 0 AND 100),
    factors text NOT NULL DEFAULT '[]',
    set_by text NOT NULL CHECK (set_by IN ('calculation', 'staff', 'screening')),
    review_at date NOT NULL,
    -- What a confirmed match replaced, to restore it (RSK-066).
    before_match text,
    restricted boolean NOT NULL DEFAULT true
);
CREATE INDEX rating_review ON risk.rating (review_at, party);
CREATE INDEX rating_restrict ON risk.rating (party) WHERE NOT restricted;
SELECT kit.keep('risk.rating', 'state');

-- Parties that must be screened again, and the runs over all parties after a list
-- update. A run continues from its position, so no party is missed (RSK-064).
CREATE TABLE risk.screen_due (
    cause_id uuid NOT NULL,
    party text PRIMARY KEY,
    cause text NOT NULL,
    done boolean NOT NULL DEFAULT false
);
CREATE INDEX screen_due_open ON risk.screen_due (party) WHERE NOT done;
SELECT kit.keep('risk.screen_due', 'state');

CREATE TABLE risk.rescreen (
    cause_id uuid NOT NULL,
    list text NOT NULL, version text NOT NULL,
    position text NOT NULL DEFAULT '',
    done boolean NOT NULL DEFAULT false,
    PRIMARY KEY (list, version)
);
CREATE INDEX rescreen_open ON risk.rescreen (list) WHERE NOT done;
SELECT kit.keep('risk.rescreen', 'state');

-- What stands against these parties and this movement (risk.md 4.2 steps 3 and 4).
CREATE FUNCTION risk.standing(
    p_parties text[], p_movement text, p_payee text, p_needed boolean, p_max_age integer
) RETURNS TABLE (subject text, rating text, unclear boolean, hold_each boolean)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH fresh AS (
        SELECT count(*) > 0 AND bool_and(l.published_at >
            transaction_timestamp() - make_interval(secs => p_max_age)) AS ok
        FROM risk.list_state AS l
    )
    SELECT p.subject,
        r.rating,
        EXISTS (SELECT 1 FROM risk.screening AS s
            WHERE s.subject = p.subject AND s.state IN ('requested', 'unclear'))
        OR EXISTS (SELECT 1 FROM risk.screening AS s
            WHERE s.movement = p_movement AND s.state IN ('requested', 'unclear'))
        OR p_needed AND p.subject = p_payee AND (NOT f.ok OR NOT EXISTS (
            SELECT 1 FROM risk.screening AS s
            WHERE s.movement = p_movement AND s.subject = p_payee
                AND s.state IN ('clear', 'no_match'))),
        EXISTS (SELECT 1 FROM risk.case_file AS c
            WHERE c.party = p.subject AND c.kind = 'aml' AND c.state = 'decided'
                AND c.result = 'suspicion' AND c.way = 'hold_each_payment')
    FROM unnest(p_parties) AS p (subject)
    CROSS JOIN fresh AS f
    LEFT JOIN risk.rating AS r ON r.party = p.subject;
$$;
GRANT EXECUTE ON FUNCTION risk.standing(text[], text, text, boolean, integer)
TO risk_write, risk_read;

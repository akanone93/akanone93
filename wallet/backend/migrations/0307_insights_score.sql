-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Views of the credit score (INS-050 to INS-053). A view is reserved before the bureau is asked
-- and counts against the month while it is asked and once it is shown; an attempt without an
-- answer counts for nothing. The figures are kept for the latest view only.

CREATE TABLE insight.score_view (
    caller text NOT NULL CHECK (length(caller) BETWEEN 1 AND 200),
    key text NOT NULL CHECK (key ~ '^[0-9a-f-]{36}$'),
    content text NOT NULL CHECK (content ~ '^[0-9a-f]{64}$'),
    party_id text NOT NULL,
    consent_no bigint NOT NULL,
    month date NOT NULL CHECK (extract(day FROM month) = 1),
    state text NOT NULL CHECK (state IN ('asked', 'shown', 'failed')),
    asked_at timestamptz NOT NULL,
    allowed integer NOT NULL CHECK (allowed BETWEEN 0 AND 12),
    score integer,
    scale integer,
    as_of date,
    -- The closed list of the module (INS-062): no word of the bureau is kept.
    factor_codes text CHECK (length(factor_codes) <= 2100 AND string_to_array(factor_codes, ' ')
        <@ ARRAY['history', 'payment_record', 'amounts_owed', 'new_requests',
            'kinds_of_credit']),
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, key),
    CHECK (state = 'shown' OR score IS NULL),
    CHECK ((score IS NULL) = (scale IS NULL) AND (score IS NULL) = (as_of IS NULL)
        AND (score IS NULL) = (factor_codes IS NULL)),
    CHECK (score IS NULL OR (scale > 0 AND score BETWEEN 0 AND scale))
);
CREATE INDEX score_view_party ON insight.score_view (party_id, month, asked_at);
SELECT kit.keep('insight.score_view', 'passing');
CREATE TRIGGER a_consent BEFORE INSERT OR UPDATE ON insight.score_view
    FOR EACH ROW EXECUTE FUNCTION insight.guard_consent();
ALTER TABLE insight.score_view ENABLE ALWAYS TRIGGER a_consent;

-- Runs after a_consent, which holds the person's status: two views of one person are counted
-- one after the other. A view that is still asked counts for two minutes, far longer than the
-- bureau is waited for.
CREATE FUNCTION insight.guard_score() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'asked' THEN
            RAISE EXCEPTION 'a view is reserved before it is shown' USING ERRCODE = 'WC003';
        END IF;
        IF (SELECT count(*) FROM insight.score_view AS v
            WHERE v.party_id = NEW.party_id AND v.month = NEW.month
                AND (v.state = 'shown' OR (v.state = 'asked'
                    AND v.asked_at > NEW.asked_at - interval '2 minutes'))) >= NEW.allowed THEN
            RAISE EXCEPTION 'the views of the month are used' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.caller <> OLD.caller OR NEW.key <> OLD.key OR NEW.content <> OLD.content
        OR NEW.month <> OLD.month OR NEW.asked_at <> OLD.asked_at
        OR NEW.allowed <> OLD.allowed OR OLD.state = 'failed'
        OR (OLD.state = 'shown' AND (NEW.state <> 'shown' OR NEW.score IS NOT NULL)) THEN
        RAISE EXCEPTION 'a view does not change in this way' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'asked' AND NEW.state = 'shown' AND (SELECT count(*)
        FROM insight.score_view AS v
        WHERE v.party_id = NEW.party_id AND v.month = NEW.month AND v.state = 'shown')
        >= NEW.allowed THEN
        RAISE EXCEPTION 'the views of the month are used' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER b_guard BEFORE INSERT OR UPDATE ON insight.score_view
    FOR EACH ROW EXECUTE FUNCTION insight.guard_score();
ALTER TABLE insight.score_view ENABLE ALWAYS TRIGGER b_guard;

CREATE OR REPLACE FUNCTION insight.erase(p_party text) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM insight.status AS s
    WHERE s.party_id = p_party AND s.state = 'erasing' FOR NO KEY UPDATE;
    IF NOT FOUND THEN
        RETURN false;
    END IF;
    DELETE FROM insight.request WHERE party_id = p_party;
    DELETE FROM insight.score_view WHERE party_id = p_party;
    DELETE FROM insight.forecast WHERE party_id = p_party;
    DELETE FROM insight.warning WHERE party_id = p_party;
    DELETE FROM insight.recurring WHERE party_id = p_party;
    DELETE FROM insight.budget_period WHERE party_id = p_party;
    DELETE FROM insight.budget WHERE party_id = p_party;
    DELETE FROM insight.part WHERE party_id = p_party;
    DELETE FROM insight.entry WHERE party_id = p_party;
    DELETE FROM insight.receiver_rule WHERE party_id = p_party;
    UPDATE insight.status SET state = 'off', erase_due_at = NULL, consent_record_id = NULL
    WHERE party_id = p_party;
    RETURN true;
END;
$$;

REVOKE DELETE ON insight.score_view FROM insight_write;

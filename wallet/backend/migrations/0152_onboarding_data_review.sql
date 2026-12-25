-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Periodic review of the data of a customer (ONB-077 to 079). Personal data: none here.

CREATE TABLE onboarding.data_review (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    party_id text NOT NULL CHECK (party_id ~ '^pty_'),
    rating text CHECK (rating IN ('low', 'medium', 'high')),
    since date NOT NULL,
    due_on date NOT NULL,
    state text NOT NULL CHECK (state IN ('scheduled', 'reminded', 'overdue', 'done')),
    level_before text,
    lowered_to text,
    lowered boolean NOT NULL DEFAULT false,
    asked_at timestamptz,
    CONSTRAINT due_later CHECK (due_on > since),
    CONSTRAINT levels_together CHECK ((level_before IS NULL) = (lowered_to IS NULL)),
    CONSTRAINT lowered_from CHECK (NOT lowered OR lowered_to IS NOT NULL),
    CONSTRAINT only_when_overdue CHECK (level_before IS NULL OR state IN ('overdue', 'done'))
);
CREATE UNIQUE INDEX one_open_review ON onboarding.data_review (party_id) WHERE state <> 'done';
CREATE INDEX review_due ON onboarding.data_review (due_on, id) WHERE state <> 'done';
SELECT kit.keep('onboarding.data_review', 'state');

CREATE FUNCTION onboarding.guard_review() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'scheduled' OR NEW.level_before IS NOT NULL THEN
            RAISE EXCEPTION 'a review begins scheduled' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.party_id <> OLD.party_id OR NEW.since <> OLD.since OR OLD.state = 'done'
        OR (OLD.level_before IS NOT NULL AND (NEW.level_before IS DISTINCT FROM OLD.level_before
            OR NEW.lowered_to IS DISTINCT FROM OLD.lowered_to))
        OR (OLD.lowered AND NOT NEW.lowered) THEN
        RAISE EXCEPTION 'this column does not change' USING ERRCODE = 'WC003';
    END IF;
    -- What a customer loses is decided once, when the review becomes overdue.
    IF OLD.state = 'overdue' AND (NEW.state NOT IN ('overdue', 'done')
        OR (OLD.level_before IS NULL AND NEW.level_before IS NOT NULL)) THEN
        RAISE EXCEPTION 'this change of state is not drawn' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_review BEFORE INSERT OR UPDATE ON onboarding.data_review
    FOR EACH ROW EXECUTE FUNCTION onboarding.guard_review();

-- The measures count applications of a period (ONB-080).
CREATE INDEX application_created ON onboarding.application (created_at);

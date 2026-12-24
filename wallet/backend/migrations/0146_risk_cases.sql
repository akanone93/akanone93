-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Cases (RSK-090 to RSK-097): all kinds and states, their evidence and their times.
ALTER TABLE risk.case_file DROP CONSTRAINT case_file_kind_check;
ALTER TABLE risk.case_file ADD CONSTRAINT case_file_kind_check CHECK (kind IN
    ('held_movement', 'screening', 'fraud', 'aml', 'insider', 'customer_report', 'rating'));
ALTER TABLE risk.case_file DROP CONSTRAINT case_file_state_check;
ALTER TABLE risk.case_file ADD CONSTRAINT case_file_state_check CHECK (state IN
    ('open', 'assigned', 'waiting', 'proposed', 'decided'));
ALTER TABLE risk.case_file ADD COLUMN touched_at timestamptz NOT NULL
    DEFAULT transaction_timestamp();
ALTER TABLE risk.case_file ADD COLUMN raised_at timestamptz;
CREATE INDEX case_kind ON risk.case_file (kind, id);
CREATE INDEX case_claimed ON risk.case_file (touched_at) WHERE state = 'assigned';
CREATE INDEX case_due ON risk.case_file (due_at) WHERE state <> 'decided';

CREATE OR REPLACE FUNCTION risk.note_decided() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state = 'decided' THEN
        NEW.decided_at := transaction_timestamp();
    END IF;
    NEW.touched_at := transaction_timestamp();
    RETURN NEW;
END;
$$;

-- Evidence is only added, and not to a decided case (RSK-097).
CREATE TABLE risk.evidence (
    cause_id uuid NOT NULL,
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    case_id uuid NOT NULL REFERENCES risk.case_file (id),
    kind text NOT NULL CHECK (kind IN
        ('decision', 'movement', 'screening', 'note', 'document', 'other')),
    reference text NOT NULL CHECK (reference <> ''),
    added_by text NOT NULL,
    added_at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
CREATE UNIQUE INDEX evidence_once ON risk.evidence (case_id, kind, reference);
SELECT kit.keep('risk.evidence', 'history');

CREATE FUNCTION risk.guard_evidence() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM risk.case_file AS c
        WHERE c.id = NEW.case_id AND c.state = 'decided') THEN
        RAISE EXCEPTION 'a decided case takes no evidence' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON risk.evidence
    FOR EACH ROW EXECUTE FUNCTION risk.guard_evidence();

-- The links of staff are written by two persons, never by the one they are about.
ALTER TABLE risk.staff_link ADD COLUMN first_staff text;
ALTER TABLE risk.staff_link ADD COLUMN second_staff text;
ALTER TABLE risk.staff_link ADD CONSTRAINT staff_link_two CHECK (
    first_staff <> second_staff AND staff NOT IN (first_staff, second_staff));

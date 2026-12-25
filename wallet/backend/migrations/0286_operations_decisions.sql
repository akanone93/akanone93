-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Decisions on items and their deadlines (OPS-046, 050, 051).
ALTER TABLE operations.item
    ADD COLUMN proposal text,
    ADD COLUMN proposed_by text,
    ADD COLUMN change_id text,
    ADD COLUMN decision text,
    ADD COLUMN decided_by text,
    ADD COLUMN approved_by text,
    ADD COLUMN decided_at timestamptz,
    ADD COLUMN overdue_told boolean NOT NULL DEFAULT false,
    ADD COLUMN auto_escalated boolean NOT NULL DEFAULT false,
    ADD CONSTRAINT item_not_own_approval CHECK (approved_by IS NULL OR approved_by <> decided_by),
    ADD CONSTRAINT item_proposed CHECK (state <> 'proposed' OR (proposal IS NOT NULL
        AND proposed_by IS NOT NULL AND change_id IS NOT NULL));
CREATE INDEX item_late ON operations.item (deadline_at) WHERE state <> 'decided';
CREATE INDEX item_decided ON operations.item (kind, decided_at) WHERE state = 'decided';

-- Who has decided or proposed about which subject: that person gets no further item of it.
CREATE TABLE operations.decided (
    subject_id text NOT NULL,
    person_id text NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (subject_id, person_id)
);
SELECT kit.keep('operations.decided', 'history');

-- Whoever writes: nobody holds an item of a subject that the person has decided before.
CREATE FUNCTION operations.guard_decided() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state = 'claimed' AND OLD.state <> 'claimed' AND OLD.state <> 'waiting'
        AND EXISTS (SELECT FROM operations.decided AS d
            WHERE d.subject_id = NEW.subject_id AND d.person_id = NEW.claimed_by) THEN
        RAISE EXCEPTION 'own earlier decision' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_item_decided BEFORE UPDATE ON operations.item
    FOR EACH ROW EXECUTE FUNCTION operations.guard_decided();

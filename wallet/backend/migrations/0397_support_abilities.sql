-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The abilities of staff of ADR W-0022: each use leaves one record that nobody changes.
CREATE TABLE support.ability_record (
    id uuid PRIMARY KEY,
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    ability text NOT NULL CHECK (ability IN ('book_credit', 'compensate', 'see_evidence',
        'claim_complaint', 'ask_question', 'name_concerned', 'release_file')),
    staff text NOT NULL CHECK (staff <> ''),
    second text,
    subject uuid NOT NULL,
    party_id uuid NOT NULL,
    reason bytea NOT NULL,
    cause_id uuid NOT NULL,
    CHECK (second IS DISTINCT FROM staff),
    CHECK (ability NOT IN ('book_credit', 'compensate') OR second IS NOT NULL));
CREATE INDEX ability_subject ON support.ability_record (subject, at);
SELECT kit.keep('support.ability_record', 'history');

CREATE FUNCTION support.guard_ability() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    -- A complaint that concerns the person is not the person's to work.
    IF EXISTS (SELECT 1 FROM support.complaint AS c
            WHERE c.id = NEW.subject AND c.about_staff IN (NEW.staff, NEW.second)) THEN
        RAISE EXCEPTION 'who is concerned does not work it' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON support.ability_record
    FOR EACH ROW EXECUTE FUNCTION support.guard_ability();

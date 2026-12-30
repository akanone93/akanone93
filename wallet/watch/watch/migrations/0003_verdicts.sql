-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- What the stricter verdicts need: the kind of each key, the approved releases, permits with
-- what they permit, the movement of a hold, and the mark of each instance.
ALTER TABLE watch.person_key ADD COLUMN kind text NOT NULL CHECK (kind IN ('phone', 'approval'));

-- The watch's own copy of the approved releases, set at the installation. A stopped one is
-- taken out. An empty table allows nothing (PRF-020).
CREATE TABLE watch.release_shown (digest text, language text, PRIMARY KEY (digest, language));

ALTER TABLE watch.permit
    ADD COLUMN statement bytea NOT NULL UNIQUE,
    ADD COLUMN amount bigint NOT NULL CHECK (amount > 0),
    ADD COLUMN currency text NOT NULL,
    ADD COLUMN destination text NOT NULL,
    ADD COLUMN connector text,
    ADD COLUMN executed boolean NOT NULL DEFAULT false;
CREATE INDEX permit_movement ON watch.permit (movement);

ALTER TABLE watch.hold ADD COLUMN movement uuid;
CREATE INDEX hold_movement ON watch.hold (movement);

-- A journal is reversed once; the reversal is judged against the lines of the one it names.
CREATE INDEX journal_reverses ON watch.journal (reverses) WHERE reverses IS NOT NULL;

ALTER TABLE watch.head
    ADD COLUMN marked_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    ADD COLUMN mark_ms bigint NOT NULL DEFAULT 0;

-- A head only moves on: a chain cannot be wound back and a mark cannot be used again.
CREATE OR REPLACE FUNCTION watch.head_moves_on() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.seq < OLD.seq OR NEW.end_lsn < OLD.end_lsn OR NEW.mark_ms < OLD.mark_ms
        OR (NEW.seq = OLD.seq AND NEW.hash <> OLD.hash)
    THEN RAISE EXCEPTION 'a chain does not go back' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;

GRANT SELECT ON watch.release_shown TO wallet_watch;
GRANT UPDATE (marked_at, mark_ms) ON watch.head TO wallet_watch;
GRANT UPDATE (executed) ON watch.permit TO wallet_watch;

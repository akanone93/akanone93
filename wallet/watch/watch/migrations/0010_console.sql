-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The watch's own copy of the staff key list, and the sessions of the console (SAF-064 to 066).
-- What has ended stays ended: an end is a row that nothing removes and nothing turns back.
CREATE TABLE watch.console_key (
    credential bytea PRIMARY KEY,
    staff text,
    public bytea,
    first_ms bigint,
    last_ms bigint,
    counter bigint NOT NULL DEFAULT 0,
    ended boolean NOT NULL DEFAULT false
);
CREATE TABLE watch.console_person_ended (staff text PRIMARY KEY);
CREATE TABLE watch.console_right (
    id text PRIMARY KEY,
    staff text,
    name text,
    ended boolean NOT NULL DEFAULT false
);
CREATE INDEX console_right_staff ON watch.console_right (staff) WHERE NOT ended;
-- When the newest copy was made; an older copy does not make it older.
INSERT INTO watch.counter VALUES ('staff_copy_ms', 0);
CREATE TABLE watch.console_challenge (challenge bytea PRIMARY KEY, expires_ms bigint NOT NULL);
CREATE INDEX console_challenge_expiry ON watch.console_challenge (expires_ms);
CREATE TABLE watch.console_session (
    token bytea PRIMARY KEY,
    staff text NOT NULL,
    credential bytea NOT NULL,
    expires_ms bigint NOT NULL
);
CREATE INDEX console_session_expiry ON watch.console_session (expires_ms);
CREATE INDEX record_config ON watch.record (part, at_ms DESC, seq DESC)
    WHERE kind = 'config' AND number IS NOT NULL;

CREATE FUNCTION watch.ended_stays() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF OLD.ended AND NOT NEW.ended
    THEN RAISE EXCEPTION 'what has ended stays ended' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER ended_stays BEFORE UPDATE ON watch.console_key
    FOR EACH ROW EXECUTE FUNCTION watch.ended_stays();
CREATE TRIGGER ended_stays BEFORE UPDATE ON watch.console_right
    FOR EACH ROW EXECUTE FUNCTION watch.ended_stays();

GRANT SELECT, INSERT ON watch.console_key, watch.console_person_ended, watch.console_right,
    watch.console_challenge, watch.console_session TO wallet_watch;
GRANT UPDATE (counter, ended) ON watch.console_key TO wallet_watch;
GRANT UPDATE (ended) ON watch.console_right TO wallet_watch;
GRANT DELETE ON watch.console_challenge, watch.console_session TO wallet_watch;

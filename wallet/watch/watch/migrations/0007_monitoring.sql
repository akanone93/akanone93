-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Signals on their way to the monitoring of the institution (SCR-121). The program may not
-- remove one, change its content or unsend it.
CREATE TABLE watch.signal_out (
    n bigserial PRIMARY KEY,
    stream text NOT NULL,
    seq bigint NOT NULL,
    entry text NOT NULL,
    queued_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    tried integer NOT NULL DEFAULT 0 CHECK (tried >= 0),
    sent_at timestamptz,
    UNIQUE (stream, seq)
);
CREATE INDEX signal_waiting ON watch.signal_out (n) WHERE sent_at IS NULL;

CREATE FUNCTION watch.signal_stays() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.tried < OLD.tried OR (OLD.sent_at IS NOT NULL AND NEW.sent_at IS DISTINCT FROM OLD.sent_at)
    THEN RAISE EXCEPTION 'a delivery is not taken back' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER signal_stays BEFORE UPDATE ON watch.signal_out
    FOR EACH ROW EXECUTE FUNCTION watch.signal_stays();

GRANT SELECT, INSERT ON watch.signal_out TO wallet_watch;
GRANT UPDATE (tried, sent_at) ON watch.signal_out TO wallet_watch;
GRANT USAGE ON SEQUENCE watch.signal_out_n_seq TO wallet_watch;

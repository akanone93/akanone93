-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- MIG-070: only a customer whose wave is open begins and ends a switch, whoever asks. Those
-- who switched stay.

ALTER TABLE migration.switch ADD COLUMN wave smallint CHECK (wave BETWEEN 1 AND 7);

CREATE FUNCTION migration.guard_switch_gate() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (OLD.state = 'old_leading' AND NEW.state = 'switching')
        OR (OLD.state = 'switching' AND NEW.state = 'new_leading') THEN
        IF NOT migration.may_switch(NEW.party_id) THEN
            RAISE EXCEPTION 'the wave of this customer is not open' USING ERRCODE = 'WC003';
        END IF;
        NEW.wave := (SELECT w.number FROM migration.wave AS w
            WHERE w.state IN ('open', 'done') ORDER BY w.number DESC LIMIT 1);
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_switch_gate BEFORE UPDATE ON migration.switch
    FOR EACH ROW EXECUTE FUNCTION migration.guard_switch_gate();

-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The operator menu of an outlet (AGT-122): its last services, and an SMS for every one.

CREATE INDEX service_recent ON agents.cash_service (outlet_id, created_at DESC, quote_id)
    WHERE state <> 'prepared';

CREATE FUNCTION agents.tell_actor() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM agents.errand('served', NEW.quote_id, NEW.actor_id, NEW.completed_at);
    RETURN NEW;
END $$;
CREATE TRIGGER tell_actor AFTER UPDATE ON agents.cash_service FOR EACH ROW
    WHEN (OLD.state = 'prepared' AND NEW.state = 'completed' AND NEW.kind = 'cash_in'
        AND NEW.actor_id IS NOT NULL)
    EXECUTE FUNCTION agents.tell_actor();

GRANT EXECUTE ON FUNCTION agents.on_duty(text, text, timestamptz, bigint) TO agents_read;

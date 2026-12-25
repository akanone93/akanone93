-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A payment that was prepared over USSD is told by message when it has ended (PMT-071).
ALTER TABLE payment.purchase
    ADD ussd boolean NOT NULL DEFAULT false,
    ADD result_sent boolean NOT NULL DEFAULT false;
CREATE INDEX purchase_untold ON payment.purchase (ended_at)
    WHERE ussd AND NOT result_sent AND state IN ('succeeded', 'failed');

CREATE FUNCTION payment.guard_channel() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (OLD.ussd AND NOT NEW.ussd) OR (OLD.result_sent AND NOT NEW.result_sent)
        OR (NEW.result_sent AND NEW.state NOT IN ('succeeded', 'failed')) THEN
        RAISE EXCEPTION 'a result is told once, after it' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_channel BEFORE UPDATE ON payment.purchase
    FOR EACH ROW EXECUTE FUNCTION payment.guard_channel();

-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The end of a payout account by its owner (W-0021): until the register of the guard has ended
-- its entry too, the account stays ended whatever writes it.

ALTER TABLE settlement.payout_account
    ADD COLUMN guard_pending boolean NOT NULL DEFAULT false,
    ADD CONSTRAINT pending_is_ended CHECK (NOT guard_pending OR ended);
CREATE INDEX payout_account_pending ON settlement.payout_account (counterparty, destination_id)
    WHERE guard_pending;

CREATE OR REPLACE FUNCTION settlement.guard_account() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' OR (NEW.counterparty, NEW.destination_id, NEW.party_id)
            IS DISTINCT FROM (OLD.counterparty, OLD.destination_id, OLD.party_id) THEN
        RAISE EXCEPTION 'an account stays with its owner' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.guard_pending AND NOT NEW.ended THEN
        RAISE EXCEPTION 'an account that is being ended stays ended' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;

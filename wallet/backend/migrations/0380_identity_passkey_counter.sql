-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A passkey that is kept on several devices has no counter: it says 0 every time (W-0022, P1
-- no. 3). A counter that was above 0 still has to go up.
CREATE OR REPLACE FUNCTION identity.guard_passkey() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'active' OR NEW.used_at IS NOT NULL THEN
            RAISE EXCEPTION 'passkey begins unused' USING ERRCODE = 'WC003';
        END IF;
        NEW.added_at := transaction_timestamp();
        RETURN NEW;
    END IF;
    IF OLD.state = 'removed'
        OR (NEW.id, NEW.party_id, NEW.public_key, NEW.thumbprint, NEW.name, NEW.approval_id,
            NEW.added_at) IS DISTINCT FROM (OLD.id, OLD.party_id, OLD.public_key,
            OLD.thumbprint, OLD.name, OLD.approval_id, OLD.added_at) THEN
        RAISE EXCEPTION 'passkey is fixed' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'removed' THEN
        IF (NEW.sign_count, NEW.used_at) IS DISTINCT FROM (OLD.sign_count, OLD.used_at) THEN
            RAISE EXCEPTION 'passkey is fixed' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.sign_count < OLD.sign_count
        OR (NEW.sign_count = OLD.sign_count AND OLD.sign_count <> 0) THEN
        RAISE EXCEPTION 'counter of a passkey did not go up' USING ERRCODE = 'WC003';
    ELSE
        NEW.used_at := transaction_timestamp();
    END IF;
    RETURN NEW;
END;
$$;

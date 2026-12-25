-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Linking of bank customers and assisted capture (ONB-050 to 056).

ALTER TABLE onboarding.application DROP CONSTRAINT application_kind_check;
ALTER TABLE onboarding.application ADD CONSTRAINT application_kind_check CHECK (kind IN
    ('new_customer', 'upgrade', 'link_customer', 'minor', 'agent', 'merchant', 'business'));
ALTER TABLE onboarding.application
    ADD COLUMN assisted_by text,
    ADD COLUMN outlet text,
    ADD COLUMN place bytea,
    ADD COLUMN assisted_device text,
    ADD COLUMN handover_until timestamptz,
    ADD COLUMN first_used boolean NOT NULL DEFAULT false,
    ADD COLUMN bank_hash bytea,
    ADD COLUMN bank_ref bytea,
    ADD CONSTRAINT captured CHECK ((assisted_by IS NULL) = (handover_until IS NULL)
        AND (assisted_by ~ '^pty_' IS NOT TRUE OR (outlet IS NOT NULL
            AND assisted_device IS NOT NULL))),
    -- Neither agent nor staff prove the number from the device they captured with.
    ADD CONSTRAINT own_phone CHECK (device IS NULL OR device IS DISTINCT FROM assisted_device),
    ADD CONSTRAINT first_use CHECK (NOT first_used
        OR (state = 'completed' AND outlet IS NOT NULL));

DROP INDEX onboarding.one_identity;
-- One identity is approved once, whichever way it came.
CREATE UNIQUE INDEX one_identity ON onboarding.application (identity_hash)
    WHERE state IN ('approved', 'completed') AND kind IN ('new_customer', 'link_customer', 'minor');
-- One bank customer is linked once.
CREATE UNIQUE INDEX one_link ON onboarding.application (bank_hash)
    WHERE state IN ('approved', 'completed');
CREATE INDEX application_captured ON onboarding.application (assisted_device)
    WHERE assisted_device IS NOT NULL;

CREATE OR REPLACE FUNCTION onboarding.claim_identity(p_hash bytea, p_application uuid)
RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7391, hashtext(encode(p_hash, 'hex')));
    RETURN EXISTS (SELECT 1 FROM onboarding.application AS a
        WHERE a.identity_hash = p_hash AND a.state IN ('approved', 'completed')
        AND a.kind IN ('new_customer', 'link_customer', 'minor') AND a.id <> p_application);
END;
$$;

CREATE FUNCTION onboarding.guard_captured() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    -- Who captured is written at the start, before any phone has proven anything.
    IF OLD.assisted_by IS NULL AND NEW.assisted_by IS NOT NULL
        AND (OLD.state <> 'started' OR OLD.device IS NOT NULL) THEN
        RAISE EXCEPTION 'capture is recorded at the start' USING ERRCODE = 'WC003';
    END IF;
    IF (OLD.assisted_by IS NOT NULL AND (NEW.assisted_by IS DISTINCT FROM OLD.assisted_by
            OR NEW.outlet IS DISTINCT FROM OLD.outlet
            OR NEW.assisted_device IS DISTINCT FROM OLD.assisted_device
            OR NEW.handover_until IS DISTINCT FROM OLD.handover_until))
        OR (OLD.first_used AND NOT NEW.first_used)
        OR (OLD.bank_hash IS NOT NULL AND NEW.bank_hash IS DISTINCT FROM OLD.bank_hash
            AND NOT NEW.purged) THEN
        RAISE EXCEPTION 'this column does not change' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_captured BEFORE UPDATE ON onboarding.application
    FOR EACH ROW EXECUTE FUNCTION onboarding.guard_captured();

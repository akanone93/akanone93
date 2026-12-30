-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Minors and organisations (ONB-060 to 063).

ALTER TABLE onboarding.application
    -- The guardian of a minor, or who acts for an organisation.
    ADD COLUMN acting_party text,
    ADD COLUMN adult_on date,
    ADD COLUMN adult_asked boolean NOT NULL DEFAULT false,
    ADD CONSTRAINT acted_for CHECK (kind NOT IN ('minor', 'agent', 'merchant', 'business')
        OR acting_party IS NOT NULL OR purged),
    -- Nobody is his own guardian.
    ADD CONSTRAINT not_oneself CHECK (acting_party IS NULL OR acting_party IS DISTINCT FROM party_id);
-- One open application of a kind for an organisation that a person registers.
CREATE UNIQUE INDEX one_open_organisation ON onboarding.application (acting_party, kind)
    WHERE kind IN ('agent', 'merchant', 'business')
        AND state NOT IN ('completed', 'refused', 'abandoned', 'expired');
CREATE INDEX application_grown ON onboarding.application (adult_on)
    WHERE adult_on IS NOT NULL AND NOT adult_asked;
CREATE INDEX application_minor ON onboarding.application (party_id) WHERE kind = 'minor';

CREATE FUNCTION onboarding.guard_acting() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.acting_party IS DISTINCT FROM OLD.acting_party AND NOT NEW.purged)
        OR (OLD.adult_on IS NOT NULL AND NEW.adult_on IS DISTINCT FROM OLD.adult_on)
        OR (OLD.adult_asked AND NOT NEW.adult_asked) THEN
        RAISE EXCEPTION 'this column does not change' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_acting BEFORE UPDATE ON onboarding.application
    FOR EACH ROW EXECUTE FUNCTION onboarding.guard_acting();

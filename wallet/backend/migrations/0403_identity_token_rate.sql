-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- identity.tokenRate (identity.md §9, IDN-059): how many tokens were asked for in each minute.
-- The count only grows, so that the rate cannot be won back.

CREATE TABLE identity.token_rate (
    minute timestamptz PRIMARY KEY,
    signed integer NOT NULL CHECK (signed BETWEEN 1 AND 100000),
    told boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL
);
COMMENT ON TABLE identity.token_rate IS 'Tokens of each minute, and whether the watch was told.';
SELECT kit.keep('identity.token_rate', 'passing');

CREATE FUNCTION identity.guard_token_rate() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.minute > transaction_timestamp() - interval '1 day' THEN
            RAISE EXCEPTION 'minute is still counted' USING ERRCODE = 'WC003';
        END IF;
        RETURN OLD;
    END IF;
    IF NEW.minute <> OLD.minute OR NEW.signed < OLD.signed OR (OLD.told AND NOT NEW.told) THEN
        RAISE EXCEPTION 'a count only grows' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE OR DELETE ON identity.token_rate
    FOR EACH ROW EXECUTE FUNCTION identity.guard_token_rate();
ALTER TABLE identity.token_rate ENABLE ALWAYS TRIGGER guard;

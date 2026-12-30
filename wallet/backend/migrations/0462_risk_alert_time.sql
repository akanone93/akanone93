-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- An alert has a longest handling time by its severity; it may shorten the time of the case that
-- it joins (RSK-113). That only persons close it, risk.guard_case checks already.
CREATE OR REPLACE FUNCTION risk.pause_case() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    used interval;
    sooner timestamptz;
BEGIN
    IF TG_OP = 'INSERT' THEN
        NEW.paused_at := NULL;
        NEW.paused_total := '0';
        NEW.info_extension := '0';
        NEW.info_allowance := 0;
        RETURN NEW;
    END IF;
    -- An alert may shorten the time of its case (RSK-113). Nothing makes a deadline longer, and
    -- that of a held payment, after which the program itself decides, never moves.
    IF NEW.due_at < OLD.due_at AND OLD.kind IN ('fraud', 'aml', 'insider')
        AND OLD.state NOT IN ('decided', 'waiting') AND NEW.state = OLD.state
        AND NEW.due_at >= OLD.at THEN
        sooner := NEW.due_at;
        NEW.due_at := OLD.due_at;
    END IF;
    IF (NEW.due_at, NEW.paused_at, NEW.paused_total, NEW.info_extension)
            IS DISTINCT FROM
            (OLD.due_at, OLD.paused_at, OLD.paused_total, OLD.info_extension)
        OR OLD.info_allowance <> 0 AND NEW.info_allowance <> OLD.info_allowance THEN
        RAISE EXCEPTION 'a deadline is not moved' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'waiting' AND OLD.state <> 'waiting' THEN
        NEW.info_extension := greatest(interval '0', least(
            NEW.info_until - transaction_timestamp(),
            NEW.info_allowance * interval '1 second' - OLD.paused_total));
        NEW.paused_at := transaction_timestamp();
        NEW.due_at := OLD.due_at + coalesce(NEW.info_extension, interval '0');
    ELSIF OLD.state = 'waiting' AND NEW.state <> 'waiting' THEN
        used := least(transaction_timestamp() - OLD.paused_at, OLD.info_extension);
        NEW.due_at := OLD.due_at - (OLD.info_extension - used);
        NEW.paused_total := OLD.paused_total + used;
        NEW.paused_at := NULL;
        NEW.info_extension := '0';
    END IF;
    NEW.due_at := coalesce(sooner, NEW.due_at);
    RETURN NEW;
END;
$$;

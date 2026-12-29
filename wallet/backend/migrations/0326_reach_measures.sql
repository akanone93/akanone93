-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Counts of access by day and group, without any party (RCH-080), and what is removed when a
-- customer is closed (RCH-082). Every word is one of a list or a language code, so that no ID
-- and no free text fits into a count.

CREATE TABLE reach.access_measure (
    day date NOT NULL DEFAULT current_date,
    language text NOT NULL CHECK (language ~ '^[a-z]{2,3}(-[A-Z][a-z]{3})?(-[A-Z]{2})?$'),
    mode text NOT NULL CHECK (mode IN ('standard', 'simple')),
    channel text NOT NULL CHECK (channel IN ('app', 'ussd', 'portal')),
    screen_reader boolean NOT NULL,
    task text NOT NULL CHECK (task IN ('visit', 'send', 'pay', 'cash', 'sign_up', 'complaint',
        'balance', 'airtime', 'block_card')),
    started bigint NOT NULL DEFAULT 0 CHECK (started >= 0),
    succeeded bigint NOT NULL DEFAULT 0 CHECK (succeeded >= 0),
    abandoned bigint NOT NULL DEFAULT 0 CHECK (abandoned >= 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (day, task, language, mode, channel, screen_reader)
);
SELECT kit.keep('reach.access_measure', 'state');

-- A count moves up by one at a time.
CREATE FUNCTION reach.guard_measure() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.started + NEW.succeeded + NEW.abandoned <> 1 THEN
            RAISE EXCEPTION 'a count begins at one' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (NEW.day, NEW.task, NEW.language, NEW.mode, NEW.channel, NEW.screen_reader)
        IS DISTINCT FROM (OLD.day, OLD.task, OLD.language, OLD.mode, OLD.channel,
        OLD.screen_reader)
        OR NEW.started < OLD.started OR NEW.succeeded < OLD.succeeded
        OR NEW.abandoned < OLD.abandoned
        OR NEW.started + NEW.succeeded + NEW.abandoned
            <> OLD.started + OLD.succeeded + OLD.abandoned + 1 THEN
        RAISE EXCEPTION 'a count moves up by one' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER reach_guard BEFORE INSERT OR UPDATE ON reach.access_measure
    FOR EACH ROW EXECUTE FUNCTION reach.guard_measure();
ALTER TABLE reach.access_measure ENABLE ALWAYS TRIGGER reach_guard;

-- Everything that is kept of one person. The callers are the names under which answers to the
-- person's keys are kept.
CREATE FUNCTION reach.forget_customer(p_party uuid, p_callers text[]) RETURNS uuid
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7321, hashtext(p_party::text));
    DELETE FROM reach.preference WHERE party_id = p_party;
    DELETE FROM reach.membership WHERE party_id = p_party;
    DELETE FROM reach.language_notice WHERE party_id = p_party;
    DELETE FROM reach.answer WHERE caller = ANY (p_callers);
    RETURN p_party;
END;
$$;
GRANT EXECUTE ON FUNCTION reach.forget_customer(uuid, text[]) TO reach_write;

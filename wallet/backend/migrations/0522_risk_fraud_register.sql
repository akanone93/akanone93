-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Accounts confirmed as used for fraud, as the register of the country learns them (RSK-111).
-- The entry of the list leads: its second person starts the time, its end by staff takes the
-- report back. The full number stands here sealed, only until nobody needs it any more.
CREATE TABLE risk.reported_account (
    cause_id uuid NOT NULL,
    entry_id uuid PRIMARY KEY REFERENCES risk.list_entry (id),
    institution text NOT NULL CHECK (length(institution) BETWEEN 1 AND 35),
    number_sealed bytea CHECK (octet_length(number_sealed) BETWEEN 29 AND 63),
    reason_code text NOT NULL CHECK (reason_code <> ''),
    within_minutes integer NOT NULL CHECK (within_minutes BETWEEN 0 AND 10080),
    state text NOT NULL DEFAULT 'proposed' CHECK (state IN
        ('proposed', 'due', 'entered', 'withdrawn', 'dropped', 'lapsed')),
    due_at timestamptz,
    withdraw_by timestamptz,
    attempts integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    next_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    entry_ref text CHECK (length(entry_ref) BETWEEN 1 AND 64 AND entry_ref !~ '[[:cntrl:]]'),
    entered_at timestamptz,
    withdrawn_at timestamptz,
    told_at timestamptz,
    CHECK ((number_sealed IS NULL) = (state IN ('withdrawn', 'dropped', 'lapsed'))),
    CHECK ((due_at IS NULL) = (state = 'proposed' OR state = 'dropped' AND attempts = 0)),
    CHECK ((entered_at IS NULL) = (state IN ('proposed', 'due', 'dropped'))),
    CHECK ((entry_ref IS NULL) = (entered_at IS NULL)),
    CHECK ((withdrawn_at IS NULL) = (state <> 'withdrawn')),
    CHECK (state <> 'withdrawn' OR withdraw_by IS NOT NULL),
    CHECK (told_at IS NULL OR state = 'withdrawn')
);
CREATE INDEX reported_account_next ON risk.reported_account (next_at)
    WHERE state IN ('due', 'entered', 'withdrawn') AND told_at IS NULL;
CREATE INDEX reported_account_number ON risk.reported_account (state)
    WHERE state IN ('entered', 'proposed');
SELECT kit.keep('risk.reported_account', 'state');

CREATE FUNCTION risk.guard_reported_account() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    e risk.list_entry;
BEGIN
    SELECT x.* INTO e FROM risk.list_entry AS x WHERE x.id = NEW.entry_id;
    IF TG_OP = 'INSERT' THEN
        IF e.list <> 'block' OR e.subject_kind <> 'account' OR e.state <> 'provisional'
            OR NEW.state <> 'proposed' OR NEW.attempts <> 0 OR NEW.withdraw_by IS NOT NULL
        THEN
            RAISE EXCEPTION 'only a new block of an account is reported' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.entry_id, NEW.institution, NEW.reason_code, NEW.within_minutes)
            IS DISTINCT FROM (OLD.entry_id, OLD.institution, OLD.reason_code, OLD.within_minutes)
        OR NEW.number_sealed IS NOT NULL AND NEW.number_sealed IS DISTINCT FROM OLD.number_sealed
        OR OLD.due_at IS NOT NULL AND NEW.due_at IS DISTINCT FROM OLD.due_at
            AND NOT (NEW.state = 'dropped' AND NEW.due_at IS NULL)
        OR OLD.withdraw_by IS NOT NULL AND NEW.withdraw_by IS DISTINCT FROM OLD.withdraw_by
        OR OLD.entered_at IS NOT NULL AND (NEW.entered_at, NEW.entry_ref)
            IS DISTINCT FROM (OLD.entered_at, OLD.entry_ref)
        OR OLD.withdrawn_at IS NOT NULL AND NEW.withdrawn_at IS DISTINCT FROM OLD.withdrawn_at
        OR OLD.told_at IS NOT NULL OR OLD.state IN ('dropped', 'lapsed')
        OR NEW.attempts < OLD.attempts
    THEN
        RAISE EXCEPTION 'a report of an account does not change' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND NOT (CASE OLD.state || ' ' || NEW.state
        -- Two different persons have signed: the list itself holds that.
        WHEN 'proposed due' THEN e.state = 'active' AND e.confirmed_by IS NOT NULL
        WHEN 'proposed dropped' THEN e.state = 'ended' OR e.confirm_by <= transaction_timestamp()
        -- After the first attempt the register can have it, so the answer is waited for.
        WHEN 'due dropped' THEN e.state = 'ended' AND OLD.attempts = 0
        WHEN 'due entered' THEN OLD.attempts > 0
        WHEN 'entered withdrawn' THEN OLD.withdraw_by IS NOT NULL AND e.state = 'ended'
        WHEN 'entered lapsed' THEN OLD.withdraw_by IS NULL
            AND e.expires_at <= transaction_timestamp()
        ELSE false END)
    THEN
        RAISE EXCEPTION 'a report of an account goes its way' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON risk.reported_account
    FOR EACH ROW EXECUTE FUNCTION risk.guard_reported_account();

-- The decision of staff and the duty towards the register are one change.
CREATE FUNCTION risk.follow_list_entry() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state = 'active' THEN
        UPDATE risk.reported_account AS r SET state = 'due',
            due_at = transaction_timestamp() + make_interval(mins => r.within_minutes),
            next_at = transaction_timestamp()
        WHERE r.entry_id = NEW.id AND r.state = 'proposed';
    ELSE
        UPDATE risk.reported_account AS r SET state = 'dropped', number_sealed = NULL, due_at = NULL
        WHERE r.entry_id = NEW.id AND r.state IN ('proposed', 'due') AND r.attempts = 0;
        UPDATE risk.reported_account AS r SET next_at = transaction_timestamp(),
            withdraw_by = transaction_timestamp() + interval '24 hours'
        WHERE r.entry_id = NEW.id AND r.state IN ('due', 'entered') AND r.withdraw_by IS NULL;
    END IF;
    RETURN NULL;
END $$;
CREATE TRIGGER follow AFTER UPDATE OF state ON risk.list_entry
    FOR EACH ROW WHEN (NEW.state IS DISTINCT FROM OLD.state)
    EXECUTE FUNCTION risk.follow_list_entry();

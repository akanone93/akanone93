-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Compensation of a complaint (SUP-048). No money is booked here: the row keeps what was asked
-- of the owner of the money and what it answered. One row for each complaint.

CREATE TABLE support.compensation (
    complaint_id uuid PRIMARY KEY REFERENCES support.complaint (id),
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    asked_by text NOT NULL CHECK (asked_by <> ''),
    state text NOT NULL DEFAULT 'asked' CHECK (state IN ('asked', 'approved', 'refused')),
    approved_by text CHECK (approved_by <> ''),
    movement_id uuid,
    cause_id uuid NOT NULL,
    -- A second person, never the one who asked.
    CHECK (approved_by IS DISTINCT FROM asked_by),
    CHECK ((state = 'approved') = (approved_by IS NOT NULL)),
    CHECK ((state = 'approved') = (movement_id IS NOT NULL)));
CREATE UNIQUE INDEX compensation_movement ON support.compensation (movement_id);
SELECT kit.keep('support.compensation', 'passing');
REVOKE INSERT, DELETE ON support.compensation FROM support_write;

CREATE FUNCTION support.guard_compensation() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.complaint_id, NEW.amount, NEW.currency, NEW.asked_by)
            IS DISTINCT FROM (OLD.complaint_id, OLD.amount, OLD.currency, OLD.asked_by)
        OR OLD.state <> 'asked' THEN
        RAISE EXCEPTION 'what was asked and answered stays' USING ERRCODE = 'WC003';
    END IF;
    IF EXISTS (SELECT 1 FROM support.complaint AS c WHERE c.id = NEW.complaint_id
            AND c.about_staff = NEW.approved_by) THEN
        RAISE EXCEPTION 'who is complained about does not approve' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON support.compensation
    FOR EACH ROW EXECUTE FUNCTION support.guard_compensation();

CREATE FUNCTION support.guard_compensated() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM support.compensation AS k WHERE k.complaint_id = NEW.id
            AND k.state = 'approved' AND k.movement_id = NEW.compensation_movement_id) THEN
        RAISE EXCEPTION 'only the approved movement compensates' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_compensated BEFORE UPDATE OF compensation_movement_id ON support.complaint
    FOR EACH ROW EXECUTE FUNCTION support.guard_compensated();

-- The only way to ask: within the limit, once, and not for a complaint that was not upheld.
CREATE FUNCTION support.ask_compensation(
    p_complaint uuid, p_amount bigint, p_currency text, p_by text, p_limit bigint,
    OUT outcome text, OUT first_by text, OUT paid uuid
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_row support.compensation;
BEGIN
    PERFORM 1 FROM support.complaint AS c WHERE c.id = p_complaint
        AND c.about_staff IS DISTINCT FROM p_by
        AND (c.outcome IS NULL OR c.outcome IN ('upheld', 'partly')) FOR UPDATE;
    IF NOT FOUND THEN
        outcome := 'not_allowed';
        RETURN;
    END IF;
    SELECT k.* INTO v_row FROM support.compensation AS k WHERE k.complaint_id = p_complaint;
    IF v_row.complaint_id IS NOT NULL THEN
        outcome := CASE WHEN v_row.amount = p_amount AND v_row.currency = p_currency
            THEN v_row.state ELSE 'differs' END;
        first_by := v_row.asked_by;
        paid := v_row.movement_id;
        RETURN;
    END IF;
    IF p_amount > p_limit THEN
        outcome := 'over';
        RETURN;
    END IF;
    INSERT INTO support.compensation (complaint_id, amount, currency, asked_by)
    VALUES (p_complaint, p_amount, p_currency, p_by);
    outcome := 'asked';
    first_by := p_by;
END;
$$;
GRANT EXECUTE ON FUNCTION support.ask_compensation(uuid, bigint, text, text, bigint)
    TO support_write;

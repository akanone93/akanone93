-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Saving rules, their standing approvals and runs. A run is claimed here: a source wallet has
-- at most one unfinished run, and a rule has one run for each period.

CREATE TABLE savings.mandate (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    rule_id uuid NOT NULL,
    request_key text NOT NULL UNIQUE,
    request_content text NOT NULL,
    state text NOT NULL DEFAULT 'planned'
        CHECK (state IN ('planned', 'live', 'ending', 'ended')),
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
CREATE INDEX mandate_open ON savings.mandate (state, created_at) WHERE state <> 'ended';
SELECT kit.keep('savings.mandate', 'state');

CREATE TABLE savings.rule (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    goal_id uuid NOT NULL REFERENCES savings.goal (id),
    actor uuid NOT NULL,
    source_wallet uuid NOT NULL,
    kind text NOT NULL
        CHECK (kind IN ('fixed_plan', 'round_up', 'income_share', 'month_end_surplus')),
    period text CHECK (period IN ('daily', 'weekly', 'monthly')),
    day integer CHECK (day BETWEEN 1 AND 31),
    amount bigint CHECK (amount > 0),
    share_ppm integer CHECK (share_ppm BETWEEN 1 AND 1000000),
    threshold bigint CHECK (threshold >= 0),
    rounding_unit bigint CHECK (rounding_unit > 0),
    max_per_run bigint NOT NULL CHECK (max_per_run > 0),
    max_per_month bigint NOT NULL CHECK (max_per_month >= max_per_run),
    approval_id uuid NOT NULL,
    mandate_id uuid NOT NULL REFERENCES savings.mandate (id),
    state text NOT NULL CHECK (state IN ('active', 'paused', 'ended')),
    failures integer NOT NULL DEFAULT 0,
    start_date date NOT NULL,
    CHECK ((kind = 'fixed_plan') = (amount IS NOT NULL AND period IS NOT NULL)),
    CHECK ((kind = 'fixed_plan' AND period IS DISTINCT FROM 'daily') = (day IS NOT NULL)),
    CHECK (period IS DISTINCT FROM 'weekly' OR day <= 7),
    CHECK ((kind = 'income_share') = (share_ppm IS NOT NULL)),
    CHECK ((kind = 'month_end_surplus') = (threshold IS NOT NULL)),
    CHECK ((kind = 'round_up') = (rounding_unit IS NOT NULL)),
    CHECK (amount <= max_per_run)
);
CREATE INDEX rule_goal ON savings.rule (goal_id, id);
CREATE INDEX rule_source ON savings.rule (source_wallet, kind) WHERE state = 'active';
CREATE INDEX rule_planned ON savings.rule (kind, id) WHERE state = 'active';
SELECT kit.keep('savings.rule', 'state');

-- An ended rule stays ended; what it may move changes only with a new standing approval.
CREATE FUNCTION savings.guard_rule() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.state = 'ended' THEN
        RAISE EXCEPTION 'an ended rule stays ended' USING ERRCODE = 'WC003';
    END IF;
    IF (NEW.goal_id, NEW.actor, NEW.source_wallet, NEW.kind)
        IS DISTINCT FROM (OLD.goal_id, OLD.actor, OLD.source_wallet, OLD.kind)
    THEN
        RAISE EXCEPTION 'goal, source and kind of a rule stay' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.mandate_id = OLD.mandate_id AND (NEW.max_per_run > OLD.max_per_run
        OR NEW.max_per_month > OLD.max_per_month
        OR (NEW.period, NEW.day, NEW.amount, NEW.share_ppm, NEW.threshold, NEW.rounding_unit)
            IS DISTINCT FROM
            (OLD.period, OLD.day, OLD.amount, OLD.share_ppm, OLD.threshold, OLD.rounding_unit))
    THEN
        RAISE EXCEPTION 'a raise needs a new approval' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER rule_guard BEFORE UPDATE ON savings.rule
    FOR EACH ROW EXECUTE FUNCTION savings.guard_rule();

CREATE TABLE savings.rule_run (
    cause_id uuid NOT NULL,
    rule_id uuid NOT NULL REFERENCES savings.rule (id),
    period_key text NOT NULL,
    source_wallet uuid NOT NULL,
    amount bigint CHECK (amount > 0),
    state text NOT NULL DEFAULT 'due'
        CHECK (state IN ('due', 'claimed', 'done', 'skipped', 'failed')),
    reason text,
    movement_id uuid,
    sent_at timestamptz,
    business_date date NOT NULL,
    PRIMARY KEY (rule_id, period_key),
    CHECK ((state = 'done') = (movement_id IS NOT NULL)),
    CHECK (state <> 'done' OR sent_at IS NOT NULL)
);
CREATE UNIQUE INDEX one_unfinished_run ON savings.rule_run (source_wallet)
    WHERE state = 'claimed';
CREATE INDEX run_open ON savings.rule_run (source_wallet, state, business_date)
    WHERE state IN ('due', 'claimed');
CREATE INDEX run_month ON savings.rule_run (rule_id, business_date) WHERE sent_at IS NOT NULL;
SELECT kit.keep('savings.rule_run', 'state');

CREATE TABLE savings.roundup_item (
    cause_id uuid NOT NULL,
    rule_id uuid NOT NULL REFERENCES savings.rule (id),
    movement_id uuid NOT NULL,
    difference bigint NOT NULL CHECK (difference > 0),
    business_date date NOT NULL,
    run_key text,
    left_out boolean NOT NULL DEFAULT false,
    PRIMARY KEY (rule_id, movement_id)
);
CREATE INDEX roundup_waiting ON savings.roundup_item (business_date, rule_id)
    WHERE run_key IS NULL AND NOT left_out;
CREATE INDEX roundup_movement ON savings.roundup_item (movement_id);
SELECT kit.keep('savings.roundup_item', 'state');

CREATE TABLE savings.returned (
    cause_id uuid NOT NULL,
    movement_id uuid PRIMARY KEY
);
SELECT kit.keep('savings.returned', 'history');

-- The mandate of a request, the same for every repeat; a new rule has its ID.
CREATE FUNCTION savings.plan_mandate(
    p_fresh uuid, p_rule uuid, p_key text, p_content text
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found savings.mandate;
BEGIN
    INSERT INTO savings.mandate (id, rule_id, request_key, request_content)
    VALUES (p_fresh, coalesce(p_rule, p_fresh), p_key, p_content)
    ON CONFLICT (request_key) DO NOTHING;
    SELECT m.* INTO found FROM savings.mandate AS m WHERE m.request_key = p_key;
    RETURN CASE WHEN found.request_content = p_content
        THEN found.id::text || ' ' || found.rule_id::text ELSE 'OTHER' END;
END;
$$;

-- Creates, changes, pauses or resumes a rule: DONE, GONE or APPROVAL.
CREATE FUNCTION savings.apply_rule(p jsonb) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    want savings.rule := jsonb_populate_record(NULL::savings.rule, p);
    old savings.rule;
    fresh savings.mandate;
BEGIN
    IF NOT savings.holds_goal(want.goal_id, want.actor) THEN
        RETURN 'GONE';
    END IF;
    SELECT r.* INTO old FROM savings.rule AS r WHERE r.id = want.id FOR UPDATE;
    IF want.mandate_id IS NOT NULL THEN
        SELECT m.* INTO fresh FROM savings.mandate AS m WHERE m.id = want.mandate_id FOR UPDATE;
        IF fresh.rule_id IS DISTINCT FROM want.id OR fresh.state NOT IN ('planned', 'live') THEN
            RETURN 'GONE';
        END IF;
        UPDATE savings.mandate SET state = 'live' WHERE id = fresh.id;
    END IF;
    IF old.id IS NULL THEN
        IF want.mandate_id IS NULL THEN
            RETURN 'APPROVAL';
        END IF;
        INSERT INTO savings.rule (id, goal_id, actor, source_wallet, kind, period, day, amount,
            share_ppm, threshold, rounding_unit, max_per_run, max_per_month, approval_id,
            mandate_id, state, start_date)
        VALUES (want.id, want.goal_id, want.actor, want.source_wallet, want.kind, want.period,
            want.day, want.amount, want.share_ppm, want.threshold, want.rounding_unit,
            want.max_per_run, want.max_per_month, want.approval_id, want.mandate_id,
            want.state, want.start_date);
        RETURN 'DONE';
    END IF;
    IF old.state = 'ended' OR (old.goal_id, old.actor, old.source_wallet, old.kind)
        IS DISTINCT FROM (want.goal_id, want.actor, want.source_wallet, want.kind)
    THEN
        RETURN 'GONE';
    END IF;
    IF want.mandate_id IS NULL AND old.state = 'paused' AND want.state = 'active' THEN
        RETURN 'APPROVAL';
    END IF;
    UPDATE savings.mandate SET state = 'ending'
    WHERE id = old.mandate_id AND want.mandate_id IS NOT NULL AND id <> want.mandate_id;
    UPDATE savings.rule SET
        period = want.period, day = want.day, amount = want.amount,
        share_ppm = want.share_ppm, threshold = want.threshold,
        rounding_unit = want.rounding_unit, max_per_run = want.max_per_run,
        max_per_month = want.max_per_month,
        approval_id = CASE WHEN want.mandate_id IS NULL THEN approval_id
            ELSE want.approval_id END,
        mandate_id = coalesce(want.mandate_id, mandate_id),
        failures = CASE WHEN old.state = 'paused' AND want.state = 'active' THEN 0
            ELSE failures END,
        state = want.state
    WHERE id = want.id;
    RETURN 'DONE';
END;
$$;

-- Ends the rules of a goal, or one of them: their runs not yet started and their mandates.
CREATE FUNCTION savings.end_rules(p_goal uuid, p_rule uuid) RETURNS bigint
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    ids uuid[];
BEGIN
    SELECT array_agg(r.id) INTO ids FROM (
        SELECT x.id FROM savings.rule AS x
        WHERE x.goal_id = p_goal AND x.state <> 'ended'
            AND (p_rule IS NULL OR x.id = p_rule)
        ORDER BY x.id FOR UPDATE
    ) AS r;
    UPDATE savings.rule SET state = 'ended' WHERE id = ANY (ids);
    UPDATE savings.rule_run SET state = 'skipped', reason = 'ended'
    WHERE rule_id = ANY (ids) AND (state = 'due' OR (state = 'claimed' AND sent_at IS NULL));
    UPDATE savings.mandate SET state = 'ending'
    WHERE rule_id = ANY (ids) AND state IN ('planned', 'live');
    RETURN coalesce(cardinality(ids), 0);
END;
$$;

CREATE OR REPLACE FUNCTION savings.hand_over(p_holder uuid) RETURNS bigint
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    moved bigint;
BEGIN
    PERFORM savings.end_rules(g.id, NULL) FROM savings.goal AS g
    WHERE g.owner_party = p_holder AND g.controller_party IS NOT NULL AND g.state <> 'closed';
    UPDATE savings.goal SET controller_party = NULL, exit_requested_at = NULL,
        exit_allowed_at = NULL
    WHERE owner_party = p_holder AND controller_party IS NOT NULL AND state <> 'closed';
    GET DIAGNOSTICS moved = ROW_COUNT;
    RETURN moved;
END;
$$;

-- Mandates that must end at `movement`: replaced, ended, or planned long ago and never used.
CREATE FUNCTION savings.retire_mandates() RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE savings.mandate SET state = 'ending'
    WHERE state = 'planned' AND created_at < transaction_timestamp() - interval '1 hour';
    RETURN coalesce((SELECT string_agg(m.id::text, ' ') FROM (
        SELECT x.id FROM savings.mandate AS x WHERE x.state = 'ending'
        ORDER BY x.created_at LIMIT 100) AS m), '');
END;
$$;

CREATE FUNCTION savings.mandate_ended(p_id uuid) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE savings.mandate SET state = 'ended' WHERE id = p_id AND state = 'ending';
    SELECT 'DONE';
$$;

-- One run for each rule and period, only of an active rule.
CREATE FUNCTION savings.plan_runs(p jsonb, p_today text) RETURNS bigint
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    made bigint;
BEGIN
    INSERT INTO savings.rule_run (rule_id, period_key, source_wallet, business_date)
    SELECT r.id, w.key, r.source_wallet, p_today::date
    FROM jsonb_to_recordset(p) AS w(rule uuid, key text)
    JOIN savings.rule AS r ON r.id = w.rule AND r.state = 'active'
    ON CONFLICT DO NOTHING;
    GET DIAGNOSTICS made = ROW_COUNT;
    RETURN made;
END;
$$;

-- Collects the differences of the days before this one, one run for each rule and day.
CREATE FUNCTION savings.plan_roundups(p_today text) RETURNS bigint
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    made bigint;
BEGIN
    WITH sums AS (
        SELECT i.rule_id, r.source_wallet, sum(i.difference)::bigint AS total
        FROM savings.roundup_item AS i
        JOIN savings.rule AS r ON r.id = i.rule_id AND r.state = 'active'
        WHERE i.run_key IS NULL AND NOT i.left_out AND i.business_date < p_today::date
        GROUP BY i.rule_id, r.source_wallet
    ), runs AS (
        INSERT INTO savings.rule_run (rule_id, period_key, source_wallet, amount, business_date)
        SELECT s.rule_id, 'r' || p_today, s.source_wallet, s.total, p_today::date FROM sums AS s
        ON CONFLICT DO NOTHING
        RETURNING rule_id, period_key
    )
    UPDATE savings.roundup_item AS i SET run_key = n.period_key FROM runs AS n
    WHERE i.rule_id = n.rule_id AND i.run_key IS NULL AND NOT i.left_out
        AND i.business_date < p_today::date;
    GET DIAGNOSTICS made = ROW_COUNT;
    RETURN made;
END;
$$;

CREATE FUNCTION savings.note_payment(
    p_movement uuid, p_wallet uuid, p_amount bigint, p_today text
) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO savings.roundup_item (rule_id, movement_id, difference, business_date)
    SELECT r.id, p_movement, r.rounding_unit - p_amount % r.rounding_unit, p_today::date
    FROM savings.rule AS r
    WHERE r.source_wallet = p_wallet AND r.kind = 'round_up' AND r.state = 'active'
        AND p_amount > 0 AND p_amount % r.rounding_unit <> 0
        AND NOT EXISTS (SELECT 1 FROM savings.returned AS x WHERE x.movement_id = p_movement)
    ON CONFLICT DO NOTHING;
    SELECT 'DONE';
$$;

-- A returned payment is left out as long as its difference has not been collected.
CREATE FUNCTION savings.note_return(p_movement uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    item record;
BEGIN
    INSERT INTO savings.returned (movement_id) VALUES (p_movement) ON CONFLICT DO NOTHING;
    FOR item IN
        SELECT i.rule_id, i.difference, i.run_key FROM savings.roundup_item AS i
        WHERE i.movement_id = p_movement AND NOT i.left_out ORDER BY i.rule_id FOR UPDATE
    LOOP
        UPDATE savings.rule_run SET
            amount = nullif(amount - item.difference, 0),
            state = CASE WHEN amount = item.difference THEN 'skipped' ELSE state END,
            reason = CASE WHEN amount = item.difference THEN 'returned' END
        WHERE rule_id = item.rule_id AND period_key = item.run_key
            AND (state = 'due' OR (state = 'claimed' AND sent_at IS NULL));
        IF FOUND OR item.run_key IS NULL THEN
            UPDATE savings.roundup_item SET left_out = true
            WHERE rule_id = item.rule_id AND movement_id = p_movement;
        END IF;
    END LOOP;
    RETURN 'DONE';
END;
$$;

-- The share of money from outside, rounded down; one run for each movement and rule.
CREATE FUNCTION savings.note_income(
    p_movement uuid, p_wallet uuid, p_amount bigint, p_today text
) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO savings.rule_run (rule_id, period_key, source_wallet, amount, business_date)
    SELECT r.id, 'i' || p_movement::text, r.source_wallet,
        div(p_amount::numeric * r.share_ppm, 1000000)::bigint, p_today::date
    FROM savings.rule AS r
    WHERE r.source_wallet = p_wallet AND r.kind = 'income_share' AND r.state = 'active'
        AND div(p_amount::numeric * r.share_ppm, 1000000) > 0
    ON CONFLICT DO NOTHING;
    SELECT 'DONE';
$$;

-- CLAIMED, BUSY where the source wallet has another unfinished run, else NONE.
CREATE FUNCTION savings.claim_run(p_rule uuid, p_key text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    run savings.rule_run;
BEGIN
    SELECT x.* INTO run FROM savings.rule_run AS x
    WHERE x.rule_id = p_rule AND x.period_key = p_key;
    PERFORM pg_advisory_xact_lock(7328, hashtext(run.source_wallet::text));
    IF EXISTS (SELECT 1 FROM savings.rule_run AS o
        WHERE o.source_wallet = run.source_wallet AND o.state = 'claimed')
    THEN
        RETURN 'BUSY';
    END IF;
    UPDATE savings.rule_run SET state = 'claimed'
    WHERE rule_id = p_rule AND period_key = p_key AND state = 'due';
    RETURN CASE WHEN FOUND THEN 'CLAIMED' ELSE 'NONE' END;
END;
$$;

-- The last check before a run is sent: SEND, LIMIT of the approval, or NONE.
CREATE FUNCTION savings.send_run(p_rule uuid, p_key text, p_amount bigint) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    rule savings.rule;
    run savings.rule_run;
    month_sum numeric;
BEGIN
    SELECT r.* INTO rule FROM savings.rule AS r WHERE r.id = p_rule FOR UPDATE;
    SELECT x.* INTO run FROM savings.rule_run AS x
    WHERE x.rule_id = p_rule AND x.period_key = p_key FOR UPDATE;
    IF run.state IS DISTINCT FROM 'claimed' OR rule.state <> 'active' THEN
        RETURN 'NONE';
    END IF;
    IF run.sent_at IS NOT NULL THEN
        RETURN CASE WHEN run.amount = p_amount THEN 'SEND' ELSE 'NONE' END;
    END IF;
    SELECT coalesce(sum(o.amount), 0) INTO month_sum FROM savings.rule_run AS o
    WHERE o.rule_id = p_rule AND o.sent_at IS NOT NULL AND o.state IN ('claimed', 'done')
        AND o.business_date >= date_trunc('month', run.business_date)::date
        AND o.business_date < (date_trunc('month', run.business_date)
            + interval '1 month')::date;
    IF p_amount > rule.max_per_run OR month_sum + p_amount > rule.max_per_month THEN
        RETURN 'LIMIT';
    END IF;
    UPDATE savings.rule_run SET amount = p_amount, sent_at = transaction_timestamp()
    WHERE rule_id = p_rule AND period_key = p_key;
    RETURN 'SEND';
END;
$$;

-- Ends a claimed run once: DONE, PAUSED where the failures reach the limit, or NONE. A run
-- that was sent is not given up while its request could still be on the way.
CREATE FUNCTION savings.finish_run(
    p_rule uuid, p_key text, p_result text, p_reason text, p_movement uuid, p_limit bigint
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE savings.rule_run SET state = p_result, reason = p_reason, movement_id = p_movement
    WHERE rule_id = p_rule AND period_key = p_key AND state = 'claimed'
        AND (p_result <> 'skipped' OR sent_at IS NULL
            OR sent_at < transaction_timestamp() - interval '10 minutes');
    IF NOT FOUND THEN
        RETURN 'NONE';
    END IF;
    IF p_result = 'done' THEN
        UPDATE savings.rule SET failures = 0 WHERE id = p_rule AND state <> 'ended';
        RETURN 'DONE';
    END IF;
    UPDATE savings.rule SET failures = failures + 1 WHERE id = p_rule AND state <> 'ended';
    UPDATE savings.rule SET state = 'paused'
    WHERE id = p_rule AND state = 'active' AND failures >= p_limit;
    RETURN CASE WHEN FOUND THEN 'PAUSED' ELSE 'DONE' END;
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON savings.mandate, savings.rule, savings.rule_run,
    savings.roundup_item, savings.returned FROM savings_write;
GRANT EXECUTE ON FUNCTION savings.plan_mandate(uuid, uuid, text, text),
    savings.apply_rule(jsonb), savings.end_rules(uuid, uuid),
    savings.retire_mandates(), savings.mandate_ended(uuid), savings.plan_runs(jsonb, text),
    savings.plan_roundups(text), savings.note_payment(uuid, uuid, bigint, text),
    savings.note_return(uuid), savings.note_income(uuid, uuid, bigint, text),
    savings.claim_run(uuid, text), savings.send_run(uuid, text, bigint),
    savings.finish_run(uuid, text, text, text, uuid, bigint) TO savings_write;

-- One rule as a transaction of the module answers it.
CREATE FUNCTION savings.rule_row(p_rule uuid) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT (to_jsonb(r) || jsonb_build_object('currency', g.currency))::text
    FROM savings.rule AS r JOIN savings.goal AS g ON g.id = r.goal_id
    WHERE r.id = p_rule;
$$;
GRANT EXECUTE ON FUNCTION savings.rule_row(uuid) TO savings_write;

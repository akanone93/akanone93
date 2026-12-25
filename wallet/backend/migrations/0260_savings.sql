-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Schema and roles. Each table that follows is registered with kit.keep, which
-- gives the rights of the roles; rules that protect money are constraints here.

SELECT kit.add_module('savings');
SELECT kit.add_part('savings', '{savings}', '{}');

CREATE TABLE savings.request (
    cause_id uuid NOT NULL,
    caller text NOT NULL,
    operation text NOT NULL,
    key uuid NOT NULL,
    content text NOT NULL,
    answer text NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('savings.request', 'history');

-- The first answer of a key: NEW, SAME with the answer, or KEY_REUSED. The key stays locked
-- until the transaction ends.
CREATE FUNCTION savings.take_key(
    p_caller text, p_operation text, p_key uuid, p_content text,
    OUT outcome text, OUT first_answer text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found savings.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7326, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM savings.request AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content = p_content THEN 'SAME' ELSE 'KEY_REUSED' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END;
$$;

CREATE FUNCTION savings.keep_answer(
    p_caller text, p_operation text, p_key uuid, p_content text, p_answer text
) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO savings.request (caller, operation, key, content, answer)
    VALUES (p_caller, p_operation, p_key, p_content, p_answer)
    RETURNING 'DONE';
$$;

REVOKE INSERT, UPDATE, DELETE ON savings.request FROM savings_write;
GRANT EXECUTE ON FUNCTION savings.take_key(text, text, uuid, text),
    savings.keep_answer(text, text, uuid, text, text) TO savings_write;

CREATE TABLE savings.goal (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    owner_party uuid NOT NULL,
    controller_party uuid,
    pot_wallet uuid UNIQUE,
    name_ref uuid NOT NULL,
    picture_code text NOT NULL,
    currency text NOT NULL,
    target bigint NOT NULL CHECK (target > 0),
    target_date date,
    floor bigint NOT NULL CHECK (floor >= 0),
    lock_until date,
    lock_on_target boolean NOT NULL,
    reached boolean NOT NULL DEFAULT false,
    reached_told_for bigint,
    exit_requested_at timestamptz,
    exit_allowed_at timestamptz,
    product_code text NOT NULL,
    terms_version integer NOT NULL,
    state text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'reached', 'closed')),
    request_key text NOT NULL UNIQUE,
    request_content text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    CHECK (lock_until IS NULL OR NOT lock_on_target),
    CHECK (controller_party IS NULL OR controller_party <> owner_party),
    CHECK ((exit_requested_at IS NULL) = (exit_allowed_at IS NULL)),
    CHECK (exit_allowed_at >= exit_requested_at)
);
CREATE INDEX goal_owner ON savings.goal (owner_party, id);
CREATE INDEX goal_controller ON savings.goal (controller_party, id);
SELECT kit.keep('savings.goal', 'state');

-- A closed goal stays closed; a lock is only extended; the time of an emergency request is
-- the present one and does not move while the request stands.
CREATE FUNCTION savings.guard_goal() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.state = 'closed' THEN
        RAISE EXCEPTION 'a closed goal stays closed' USING ERRCODE = 'WC003';
    END IF;
    IF (NEW.owner_party, NEW.currency) IS DISTINCT FROM (OLD.owner_party, OLD.currency)
        OR (OLD.pot_wallet IS NOT NULL AND NEW.pot_wallet IS DISTINCT FROM OLD.pot_wallet)
    THEN
        RAISE EXCEPTION 'owner, currency and pot of a goal stay' USING ERRCODE = 'WC003';
    END IF;
    IF (OLD.lock_until IS NOT NULL
            AND (NEW.lock_until IS NULL OR NEW.lock_until < OLD.lock_until))
        OR (OLD.lock_on_target AND (NOT NEW.lock_on_target
            OR (NEW.target < OLD.target AND NOT OLD.reached)))
    THEN
        RAISE EXCEPTION 'a lock is not shortened' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.exit_requested_at IS NOT NULL
        AND NEW.exit_requested_at IS DISTINCT FROM OLD.exit_requested_at
        AND (OLD.exit_requested_at IS NOT NULL
            OR NEW.exit_requested_at <> transaction_timestamp())
    THEN
        RAISE EXCEPTION 'the time of a request is not chosen' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.exit_requested_at IS NOT NULL AND NEW.exit_requested_at IS NOT NULL
        AND NEW.exit_allowed_at IS DISTINCT FROM OLD.exit_allowed_at
    THEN
        RAISE EXCEPTION 'the time of a request is not moved' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER goal_guard BEFORE UPDATE ON savings.goal
    FOR EACH ROW EXECUTE FUNCTION savings.guard_goal();

-- Counting and adding stand under one lock for each owner.
CREATE FUNCTION savings.new_goal(
    p_id uuid, p_owner uuid, p_controller uuid, p_name uuid, p_picture text, p_terms text,
    p_target bigint, p_floor bigint, p_target_date text, p_lock text, p_on_target boolean,
    p_key text, p_content text, p_max bigint,
    OUT outcome text, OUT goal_id uuid
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found savings.goal;
BEGIN
    PERFORM pg_advisory_xact_lock(7327, hashtext(p_owner::text));
    SELECT g.* INTO found FROM savings.goal AS g WHERE g.request_key = p_key;
    IF found.id IS NOT NULL THEN
        outcome := CASE WHEN found.request_content = p_content THEN 'AGAIN' ELSE 'OTHER' END;
        goal_id := found.id;
        RETURN;
    END IF;
    IF (SELECT count(*) FROM savings.goal AS g
        WHERE g.owner_party = p_owner AND g.state <> 'closed') >= p_max
    THEN
        outcome := 'TOO_MANY';
        RETURN;
    END IF;
    INSERT INTO savings.goal (id, owner_party, controller_party, name_ref, picture_code,
        currency, target, target_date, floor, lock_until, lock_on_target, product_code,
        terms_version, request_key, request_content)
    VALUES (p_id, p_owner, p_controller, p_name, p_picture, split_part(p_terms, '|', 1),
        p_target, p_target_date::date, p_floor, p_lock::date, p_on_target,
        split_part(p_terms, '|', 2), split_part(p_terms, '|', 3)::integer, p_key, p_content);
    outcome := 'NEW';
    goal_id := p_id;
END;
$$;

-- DONE, or LOCK where the change would shorten a lock. A change of the lock or of a target
-- that locks ends an emergency request.
CREATE FUNCTION savings.change_goal(
    p_id uuid, p_name uuid, p_picture text, p_target bigint, p_floor bigint,
    p_target_date text, p_lock text, p_on_target boolean
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    old savings.goal;
    v_target bigint;
    v_lock date;
    v_on boolean;
    longer boolean;
BEGIN
    SELECT g.* INTO old FROM savings.goal AS g WHERE g.id = p_id FOR UPDATE;
    v_target := coalesce(p_target, old.target);
    v_lock := coalesce(p_lock::date, old.lock_until);
    v_on := coalesce(p_on_target, old.lock_on_target);
    IF (old.lock_until IS NOT NULL AND (v_lock < old.lock_until OR v_on))
        OR (old.lock_on_target AND (NOT v_on OR (v_target < old.target AND NOT old.reached)))
        OR (v_lock IS NOT NULL AND v_on)
    THEN
        RETURN 'LOCK';
    END IF;
    longer := v_lock IS DISTINCT FROM old.lock_until OR v_on <> old.lock_on_target
        OR (v_on AND v_target > old.target);
    UPDATE savings.goal SET
        name_ref = coalesce(p_name, name_ref),
        picture_code = coalesce(p_picture, picture_code),
        floor = coalesce(p_floor, floor),
        target_date = coalesce(p_target_date::date, target_date),
        lock_until = v_lock,
        lock_on_target = v_on,
        reached = reached AND v_target <= old.target,
        state = CASE WHEN v_target > old.target THEN 'open' ELSE state END,
        exit_requested_at = CASE WHEN longer THEN NULL ELSE exit_requested_at END,
        exit_allowed_at = CASE WHEN longer THEN NULL ELSE exit_allowed_at END,
        target = v_target
    WHERE id = p_id;
    RETURN 'DONE';
END;
$$;

CREATE TABLE savings.goal_entry (
    cause_id uuid NOT NULL,
    movement_id uuid PRIMARY KEY,
    goal_id uuid NOT NULL REFERENCES savings.goal (id),
    amount bigint NOT NULL CHECK (amount <> 0),
    business_date date NOT NULL
);
CREATE INDEX goal_entry_goal ON savings.goal_entry (goal_id, business_date);
SELECT kit.keep('savings.goal_entry', 'history');

-- Between open and reached by the balance; returns the target the first time it is reached.
CREATE FUNCTION savings.reach_goal(p_id uuid, p_balance bigint) RETURNS bigint
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    old savings.goal;
BEGIN
    SELECT g.* INTO old FROM savings.goal AS g WHERE g.id = p_id FOR UPDATE;
    IF old.state = 'closed' THEN
        RETURN NULL;
    END IF;
    IF p_balance < old.target THEN
        UPDATE savings.goal SET state = 'open' WHERE id = p_id AND state = 'reached';
        RETURN NULL;
    END IF;
    UPDATE savings.goal SET state = 'reached', reached = true, reached_told_for = old.target
    WHERE id = p_id;
    RETURN CASE WHEN old.reached_told_for IS DISTINCT FROM old.target THEN old.target END;
END;
$$;

REVOKE INSERT ON savings.goal FROM savings_write;
GRANT EXECUTE ON FUNCTION savings.new_goal(uuid, uuid, uuid, uuid, text, text, bigint,
        bigint, text, text, boolean, text, text, bigint),
    savings.change_goal(uuid, uuid, text, bigint, bigint, text, text, boolean),
    savings.reach_goal(uuid, bigint) TO savings_write;

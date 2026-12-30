-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- A second person for a movement (MOV-052, MOV-054). The need stands beside the quote and the
-- decision beside the movement; neither is ever changed or removed. The rules of both hold for
-- every role, and the module role writes them only through functions.

CREATE TABLE movement.need (
    quote_id uuid PRIMARY KEY REFERENCES movement.quote (id),
    rule text NOT NULL CHECK (rule ~ '^[a-z0-9_.]{1,60}$'),
    -- A company rule needs the decision of business, which is not built.
    set_by text NOT NULL CHECK (set_by <> 'business'),
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.need', 'history');

-- One decision for one movement, and one movement for one approval.
CREATE TABLE movement.approval (
    movement_id uuid PRIMARY KEY REFERENCES movement.movement (id),
    approval_id uuid NOT NULL UNIQUE,
    party text NOT NULL CHECK (party ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    device text NOT NULL,
    decision text NOT NULL CHECK (decision IN ('approve', 'decline')),
    content_hash bytea CHECK (octet_length(content_hash) = 32),
    decided_ms bigint NOT NULL,
    cause_id uuid NOT NULL,
    CONSTRAINT approval_content CHECK ((decision = 'approve') = (content_hash IS NOT NULL))
);
SELECT kit.keep('movement.approval', 'history');
CREATE INDEX movement_waiting ON movement.movement (created_ms, id)
    WHERE state = 'awaiting_approval';

CREATE FUNCTION movement.guard_approval() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m movement.movement%ROWTYPE;
    q movement.quote%ROWTYPE;
BEGIN
    SELECT * INTO m FROM movement.movement WHERE id = NEW.movement_id FOR UPDATE;
    SELECT * INTO q FROM movement.quote WHERE id = m.quote_id;
    IF m.state IS DISTINCT FROM 'awaiting_approval' OR NEW.party = m.party
        OR NEW.device = m.device OR NEW.decided_ms >= q.expires_ms
        OR (NEW.decision = 'approve' AND NEW.content_hash IS DISTINCT FROM q.content_hash)
        OR EXISTS (SELECT FROM movement.movement AS x WHERE x.approval_id = NEW.approval_id)
    THEN
        RAISE EXCEPTION 'no such approval' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER a_guard BEFORE INSERT ON movement.approval
    FOR EACH ROW EXECUTE FUNCTION movement.guard_approval();
ALTER TABLE movement.approval ENABLE ALWAYS TRIGGER a_guard;

-- What needs a second person is not authorised without one, and one approval is used once.
CREATE FUNCTION movement.guard_second() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF EXISTS (SELECT FROM movement.approval AS a WHERE a.approval_id = NEW.approval_id)
        THEN
            RAISE EXCEPTION 'the approval is used' USING ERRCODE = 'check_violation';
        END IF;
    ELSIF NEW.state <> OLD.state
        AND (NEW.state = 'authorised'
            OR (OLD.state = 'awaiting_approval' AND NEW.state = 'checking'))
        AND EXISTS (SELECT FROM movement.need AS n WHERE n.quote_id = NEW.quote_id)
        AND NOT EXISTS (SELECT FROM movement.approval AS a
            WHERE a.movement_id = NEW.id AND a.decision = 'approve')
    THEN
        RAISE EXCEPTION 'a second person has not approved' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER b_second BEFORE INSERT OR UPDATE ON movement.movement
    FOR EACH ROW EXECUTE FUNCTION movement.guard_second();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER b_second;

CREATE FUNCTION movement.need_second(p_quote uuid, p_rule text, p_set_by text)
RETURNS void LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO movement.need (quote_id, rule, set_by) VALUES (p_quote, p_rule, p_set_by);
$$;

-- recorded, known (the same decision again) or refused.
CREATE FUNCTION movement.decide(
    p_movement uuid, p_approval uuid, p_party text, p_device text, p_decision text,
    p_hash bytea, p_now bigint)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    a movement.approval%ROWTYPE;
BEGIN
    PERFORM FROM movement.movement AS m WHERE m.id = p_movement FOR UPDATE;
    SELECT * INTO a FROM movement.approval AS x WHERE x.movement_id = p_movement;
    IF FOUND THEN
        RETURN CASE WHEN a.party = p_party AND a.decision = p_decision
            AND (p_decision = 'decline' OR a.approval_id = p_approval)
            THEN 'known' ELSE 'refused' END;
    END IF;
    BEGIN
        INSERT INTO movement.approval
            (movement_id, approval_id, party, device, decision, content_hash, decided_ms)
        VALUES (p_movement, p_approval, p_party, p_device, p_decision, p_hash, p_now);
    EXCEPTION WHEN check_violation OR unique_violation THEN
        RETURN 'refused';
    END;
    RETURN 'recorded';
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON movement.need, movement.approval FROM movement_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    movement.need_second(uuid, text, text),
    movement.decide(uuid, uuid, text, text, text, bytea, bigint)
    TO movement_write;

-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- A joint wallet whose holders all have to confirm (WAL-041, MOV-052, MOV-054): the need names
-- the other holders, each of them decides for themself, and nothing is authorised until every
-- one has approved exactly the content of the quote, from a phone of their own, before its end.
-- Without named holders the need is the one second person of before.

ALTER TABLE movement.need ADD COLUMN holders text[] NOT NULL DEFAULT '{}';

ALTER TABLE movement.approval DROP CONSTRAINT approval_pkey;
ALTER TABLE movement.approval ADD PRIMARY KEY (movement_id, party);
ALTER TABLE movement.approval ADD COLUMN session_id uuid;
ALTER TABLE movement.approval ADD COLUMN phone_key text;

CREATE OR REPLACE FUNCTION movement.guard_approval() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m movement.movement%ROWTYPE;
    q movement.quote%ROWTYPE;
    named text[];
BEGIN
    SELECT * INTO m FROM movement.movement WHERE id = NEW.movement_id FOR UPDATE;
    SELECT * INTO q FROM movement.quote WHERE id = m.quote_id;
    SELECT n.holders INTO named FROM movement.need AS n WHERE n.quote_id = m.quote_id;
    IF m.state IS DISTINCT FROM 'awaiting_approval' OR NEW.party = m.party
        OR NEW.device = m.device OR NEW.decided_ms >= q.expires_ms
        OR (NEW.decision = 'approve' AND NEW.content_hash IS DISTINCT FROM q.content_hash)
        OR EXISTS (SELECT FROM movement.movement AS x WHERE x.approval_id = NEW.approval_id)
        OR (cardinality(named) > 0 AND (NEW.party <> ALL (named)
            OR EXISTS (SELECT FROM movement.approval AS a
                WHERE a.movement_id = NEW.movement_id AND a.device = NEW.device)))
        OR (coalesce(cardinality(named), 0) = 0 AND EXISTS (SELECT FROM movement.approval AS a
            WHERE a.movement_id = NEW.movement_id))
    THEN
        RAISE EXCEPTION 'no such approval' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

-- Whether everybody who has to has approved.
CREATE FUNCTION movement.agreed(p_movement uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT FROM movement.approval AS a
            WHERE a.movement_id = p_movement AND a.decision = 'approve')
        AND NOT EXISTS (SELECT FROM movement.approval AS a
            WHERE a.movement_id = p_movement AND a.decision = 'decline')
        AND NOT EXISTS (SELECT FROM movement.movement AS m
            JOIN movement.need AS n ON n.quote_id = m.quote_id
            CROSS JOIN unnest(n.holders) AS h(party)
            WHERE m.id = p_movement AND NOT EXISTS (SELECT FROM movement.approval AS a
                WHERE a.movement_id = m.id AND a.party = h.party AND a.decision = 'approve'));
$$;

CREATE OR REPLACE FUNCTION movement.guard_second() RETURNS trigger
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
        AND NOT movement.agreed(NEW.id)
    THEN
        RAISE EXCEPTION 'a second person has not approved' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

-- A holder who approves confirms like the payer: their session, phone and person count.
CREATE FUNCTION movement.note_approver() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO movement.confirmer (movement_id, party, session_id, phone_key, at_ms)
    VALUES (NEW.movement_id, NEW.party, NEW.session_id, NEW.phone_key, movement.db_ms());
    RETURN NULL;
END;
$$;
CREATE TRIGGER b_confirmer AFTER INSERT ON movement.approval
    FOR EACH ROW WHEN (NEW.decision = 'approve') EXECUTE FUNCTION movement.note_approver();
ALTER TABLE movement.approval ENABLE ALWAYS TRIGGER b_confirmer;

CREATE FUNCTION movement.need_holders(p_quote uuid, p_holders text[])
RETURNS void LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO movement.need (quote_id, rule, set_by, holders)
    VALUES (p_quote, 'wallet.signing_all', 'wallets', p_holders);
$$;

-- recorded, known (the same decision again) or refused. One decision of each person.
DROP FUNCTION movement.decide(uuid, uuid, text, text, text, bytea, bigint);
CREATE FUNCTION movement.decide(
    p_movement uuid, p_approval uuid, p_party text, p_device text, p_decision text,
    p_hash bytea, p_now bigint, p_session uuid, p_key text)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    a movement.approval%ROWTYPE;
BEGIN
    PERFORM FROM movement.movement AS m WHERE m.id = p_movement FOR UPDATE;
    SELECT * INTO a FROM movement.approval AS x
        WHERE x.movement_id = p_movement AND x.party = p_party;
    IF FOUND THEN
        RETURN CASE WHEN a.decision = p_decision
            AND (p_decision = 'decline' OR a.approval_id = p_approval)
            THEN 'known' ELSE 'refused' END;
    END IF;
    BEGIN
        INSERT INTO movement.approval (movement_id, approval_id, party, device, decision,
            content_hash, decided_ms, session_id, phone_key)
        VALUES (p_movement, p_approval, p_party, p_device, p_decision, p_hash, p_now,
            p_session, p_key);
    EXCEPTION WHEN check_violation OR unique_violation THEN
        RETURN 'refused';
    END;
    RETURN 'recorded';
END;
$$;

-- As before; and what all holders confirm is not authorised after the end of its content.
CREATE OR REPLACE FUNCTION movement.step(
    p_id uuid, p_from text, p_to text, p_reason text, p_now bigint)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF p_to = 'authorised' AND EXISTS (SELECT FROM movement.movement AS m
            JOIN movement.quote AS q ON q.id = m.quote_id
            JOIN movement.need AS n ON n.quote_id = m.quote_id
            WHERE m.id = p_id AND cardinality(n.holders) > 0 AND q.expires_ms <= p_now)
    THEN
        RAISE EXCEPTION 'the approvals have ended' USING ERRCODE = 'check_violation';
    END IF;
    UPDATE movement.movement AS m SET state = p_to, reason = p_reason,
        etag = m.etag + 1,
        final_ms = CASE WHEN p_to IN ('completed', 'refused', 'failed', 'cancelled', 'expired')
            THEN p_now END
        WHERE m.id = p_id AND m.state = p_from;
    RETURN FOUND;
END;
$$;

REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    movement.agreed(uuid), movement.need_holders(uuid, text[]),
    movement.decide(uuid, uuid, text, text, text, bytea, bigint, uuid, text)
    TO movement_write;
GRANT EXECUTE ON FUNCTION movement.agreed(uuid) TO movement_read;

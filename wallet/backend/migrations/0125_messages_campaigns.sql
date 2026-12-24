-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Bulk messages. What was approved cannot change, the creator cannot approve, and a stop
-- takes every message that is not handed over, in one statement.

CREATE TABLE message.campaign (
    id uuid PRIMARY KEY,
    template_key text NOT NULL,
    criteria jsonb NOT NULL,
    release text NOT NULL,
    rate int NOT NULL CHECK (rate BETWEEN 1 AND 500),
    start_at timestamptz,
    state text NOT NULL DEFAULT 'draft' CHECK (state IN
        ('draft', 'estimated', 'trial', 'approved', 'running', 'paused', 'stopped', 'finished')),
    estimate bigint NOT NULL DEFAULT 0 CHECK (estimate >= 0),
    unit_cost bigint NOT NULL CHECK (unit_cost >= 0),
    currency text NOT NULL,
    created_by text NOT NULL,
    approved_by text,
    version bigint NOT NULL DEFAULT 1,
    taken_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL,
    CHECK (approved_by IS DISTINCT FROM created_by),
    CHECK (state NOT IN ('approved', 'running', 'paused', 'finished') OR approved_by IS NOT NULL)
);
CREATE INDEX campaign_open ON message.campaign (state, id)
    WHERE state IN ('draft', 'trial', 'approved', 'running');
SELECT kit.keep('message.campaign', 'state');

CREATE TABLE message.recipient (
    campaign_id uuid NOT NULL REFERENCES message.campaign (id),
    party_id uuid NOT NULL,
    trial boolean NOT NULL DEFAULT false,
    state text NOT NULL DEFAULT 'pending' CHECK (state IN
        ('pending', 'taken', 'made', 'skipped')),
    message_id uuid,
    taken_at timestamptz,
    cause_id uuid NOT NULL,
    PRIMARY KEY (campaign_id, party_id)
);
CREATE INDEX recipient_open ON message.recipient (campaign_id, trial)
    WHERE state IN ('pending', 'taken');
SELECT kit.keep('message.recipient', 'state');
CREATE INDEX message_campaign ON message.message (campaign_id) WHERE campaign_id IS NOT NULL;

CREATE FUNCTION message.guard_campaign() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'draft' OR NEW.approved_by IS NOT NULL THEN
            RAISE EXCEPTION 'a campaign begins as a draft' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (NEW.id, NEW.template_key, NEW.criteria, NEW.release, NEW.rate, NEW.start_at,
           NEW.unit_cost, NEW.currency, NEW.created_by)
        IS DISTINCT FROM
          (OLD.id, OLD.template_key, OLD.criteria, OLD.release, OLD.rate, OLD.start_at,
           OLD.unit_cost, OLD.currency, OLD.created_by)
        OR (NEW.estimate <> OLD.estimate AND OLD.state <> 'draft')
        OR (NEW.approved_by IS DISTINCT FROM OLD.approved_by
            AND NOT (OLD.state = 'trial' AND NEW.state = 'approved'))
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
            ('draft', 'estimated'), ('estimated', 'trial'), ('trial', 'approved'),
            ('approved', 'running'), ('running', 'paused'), ('paused', 'running'),
            ('running', 'finished'), ('draft', 'stopped'), ('estimated', 'stopped'),
            ('trial', 'stopped'), ('approved', 'stopped'), ('running', 'stopped'),
            ('paused', 'stopped'))) THEN
        RAISE EXCEPTION 'change of a campaign not drawn' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON message.campaign
    FOR EACH ROW EXECUTE FUNCTION message.guard_campaign();

-- The audience is fixed when the estimate is made.
CREATE FUNCTION message.guard_recipient() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NOT EXISTS (SELECT FROM message.campaign c
                       WHERE c.id = NEW.campaign_id AND c.state = 'draft') THEN
            RAISE EXCEPTION 'the audience is fixed' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (NEW.campaign_id, NEW.party_id) IS DISTINCT FROM (OLD.campaign_id, OLD.party_id)
        OR (NEW.state <> OLD.state AND OLD.state IN ('made', 'skipped'))
        OR (NEW.trial <> OLD.trial AND NOT EXISTS (SELECT FROM message.campaign c
            WHERE c.id = NEW.campaign_id AND c.state = 'estimated')) THEN
        RAISE EXCEPTION 'change of a recipient not drawn' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON message.recipient
    FOR EACH ROW EXECUTE FUNCTION message.guard_recipient();

-- Stores the audience of a draft and makes it estimated; false if it is no draft any more.
CREATE FUNCTION message.campaign_audience(p_id uuid, p_parties uuid[]) RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM message.campaign c WHERE c.id = p_id AND c.state = 'draft' FOR UPDATE;
    IF NOT FOUND THEN
        RETURN false;
    END IF;
    INSERT INTO message.recipient (campaign_id, party_id)
    SELECT DISTINCT p_id, p FROM unnest(p_parties) AS p;
    UPDATE message.campaign c SET state = 'estimated', version = c.version + 1,
        estimate = (SELECT count(*) FROM message.recipient r WHERE r.campaign_id = p_id)
    WHERE c.id = p_id;
    RETURN true;
END $$;

-- The trial is one percent, at least one person.
CREATE FUNCTION message.campaign_trial(p_id uuid) RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_count bigint;
BEGIN
    SELECT c.estimate INTO v_count FROM message.campaign c
    WHERE c.id = p_id AND c.state = 'estimated' FOR UPDATE;
    IF NOT FOUND OR v_count = 0 THEN
        RETURN false;
    END IF;
    UPDATE message.recipient r SET trial = true
    WHERE r.campaign_id = p_id AND r.party_id IN (
        SELECT o.party_id FROM message.recipient o WHERE o.campaign_id = p_id
        ORDER BY md5(o.party_id::text || p_id::text) LIMIT (v_count + 99) / 100);
    UPDATE message.campaign c SET state = 'trial', version = c.version + 1,
        taken_at = transaction_timestamp() - interval '1 second'
    WHERE c.id = p_id;
    RETURN true;
END $$;

-- Approval of the rest by another person, after the trial and on the version that was seen.
CREATE FUNCTION message.campaign_approve(p_id uuid, p_staff text, p_second text,
    p_version bigint) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    c message.campaign%ROWTYPE;
BEGIN
    SELECT o.* INTO c FROM message.campaign o WHERE o.id = p_id FOR UPDATE;
    IF NOT FOUND THEN
        RETURN 'missing';
    ELSIF c.created_by IN (p_staff, p_second) THEN
        RETURN 'own';
    ELSIF c.version <> p_version THEN
        RETURN 'changed';
    ELSIF c.state <> 'trial' OR EXISTS (SELECT FROM message.recipient r
            WHERE r.campaign_id = p_id AND r.trial AND r.state IN ('pending', 'taken')) THEN
        RETURN 'state';
    END IF;
    UPDATE message.campaign o SET state = 'approved', approved_by = p_staff,
        version = o.version + 1 WHERE o.id = p_id;
    RETURN 'done';
END $$;

-- Pause, resume and stop. A stop skips, in the same transaction, what is not handed over.
CREATE FUNCTION message.campaign_control(p_id uuid, p_to text, p_version bigint)
RETURNS text LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    c message.campaign%ROWTYPE;
    v_id uuid;
BEGIN
    SELECT o.* INTO c FROM message.campaign o WHERE o.id = p_id FOR UPDATE;
    IF NOT FOUND THEN
        RETURN 'missing';
    ELSIF p_version IS NOT NULL AND c.version <> p_version THEN
        RETURN 'changed';
    ELSIF NOT ((p_to = 'paused' AND c.state = 'running')
            OR (p_to = 'running' AND c.state = 'paused')
            OR (p_to = 'stopped' AND c.state NOT IN ('stopped', 'finished'))) THEN
        RETURN 'state';
    END IF;
    UPDATE message.campaign o SET state = p_to, version = o.version + 1,
        taken_at = transaction_timestamp() WHERE o.id = p_id;
    IF p_to = 'stopped' THEN
        UPDATE message.recipient r SET state = 'skipped'
        WHERE r.campaign_id = p_id AND r.state IN ('pending', 'taken');
        FOR v_id IN SELECT m.id FROM message.message m WHERE m.campaign_id = p_id
            AND m.state IN ('queued', 'sent') ORDER BY m.id FOR UPDATE
        LOOP
            UPDATE message.delivery d SET state = 'skipped', reason = 'campaign_stopped'
            WHERE d.message_id = v_id AND d.state = 'queued';
            PERFORM message.settle(v_id);
        END LOOP;
    END IF;
    RETURN 'done';
END $$;

-- Recipients whose turn it is, never faster than the rate of the campaign. p_budget_used
-- pauses a running campaign.
CREATE FUNCTION message.campaign_take(p_budget_used boolean)
RETURNS TABLE (campaign_id uuid, party_id uuid, template_key text, release text)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    c message.campaign%ROWTYPE;
    v_allow int;
BEGIN
    SELECT o.* INTO c FROM message.campaign o
    WHERE (o.state IN ('trial', 'running')
            OR (o.state = 'approved'
                AND COALESCE(o.start_at, transaction_timestamp()) <= transaction_timestamp()))
        AND EXISTS (SELECT FROM message.recipient r WHERE r.campaign_id = o.id
            AND (o.state <> 'trial' OR r.trial) AND (r.state = 'pending' OR (r.state = 'taken'
                AND r.taken_at < transaction_timestamp() - interval '1 minute')))
    ORDER BY o.taken_at, o.id LIMIT 1 FOR UPDATE SKIP LOCKED;
    IF NOT FOUND THEN
        RETURN;
    END IF;
    IF c.state = 'approved' THEN
        UPDATE message.campaign o SET state = 'running', version = o.version + 1
        WHERE o.id = c.id;
        c.state := 'running';
    END IF;
    IF p_budget_used AND c.state = 'running' THEN
        UPDATE message.campaign o SET state = 'paused', version = o.version + 1
        WHERE o.id = c.id;
        RETURN;
    END IF;
    v_allow := floor(c.rate * least(1.0,
        extract(epoch FROM transaction_timestamp() - c.taken_at)));
    IF v_allow < 1 OR p_budget_used THEN
        RETURN;
    END IF;
    UPDATE message.campaign o SET taken_at = transaction_timestamp() WHERE o.id = c.id;
    RETURN QUERY UPDATE message.recipient r SET state = 'taken',
        taken_at = transaction_timestamp()
    WHERE r.campaign_id = c.id AND r.party_id IN (
        SELECT o.party_id FROM message.recipient o WHERE o.campaign_id = c.id
            AND (c.state <> 'trial' OR o.trial) AND (o.state = 'pending' OR (o.state = 'taken'
                AND o.taken_at < transaction_timestamp() - interval '1 minute'))
        ORDER BY o.party_id LIMIT v_allow)
    RETURNING r.campaign_id, r.party_id, c.template_key, c.release;
END $$;

-- What became of one recipient; the last one finishes a running campaign.
CREATE FUNCTION message.campaign_made(p_id uuid, p_party uuid, p_message uuid)
RETURNS boolean LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM message.campaign c WHERE c.id = p_id FOR UPDATE;
    UPDATE message.recipient r SET message_id = p_message,
        state = CASE WHEN p_message IS NULL THEN 'skipped' ELSE 'made' END
    WHERE r.campaign_id = p_id AND r.party_id = p_party AND r.state = 'taken';
    UPDATE message.campaign c SET state = 'finished', version = c.version + 1
    WHERE c.id = p_id AND c.state = 'running' AND NOT EXISTS (
        SELECT FROM message.recipient r
        WHERE r.campaign_id = p_id AND r.state IN ('pending', 'taken'));
    RETURN true;
END $$;

-- Pauses a running campaign of which too many handed over messages fail; true if it did.
CREATE FUNCTION message.campaign_health(p_message uuid, p_percent int) RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_id uuid;
    v_all bigint;
    v_failed bigint;
BEGIN
    SELECT m.campaign_id INTO v_id FROM message.message m WHERE m.id = p_message;
    PERFORM FROM message.campaign c WHERE c.id = v_id AND c.state = 'running' FOR UPDATE;
    IF NOT FOUND THEN
        RETURN false;
    END IF;
    SELECT count(*), count(*) FILTER (WHERE d.state = 'failed') INTO v_all, v_failed
    FROM message.message m JOIN message.delivery d ON d.message_id = m.id
    WHERE m.campaign_id = v_id AND (d.handed_over_at IS NOT NULL OR d.state = 'failed');
    IF v_failed * 100 <= v_all * p_percent THEN
        RETURN false;
    END IF;
    UPDATE message.campaign c SET state = 'paused', version = c.version + 1 WHERE c.id = v_id;
    RETURN true;
END $$;

REVOKE ALL ON FUNCTION message.campaign_audience(uuid, uuid[]), message.campaign_trial(uuid),
    message.campaign_approve(uuid, text, text, bigint),
    message.campaign_control(uuid, text, bigint), message.campaign_take(boolean),
    message.campaign_made(uuid, uuid, uuid), message.campaign_health(uuid, int) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION message.campaign_audience(uuid, uuid[]), message.campaign_trial(uuid),
    message.campaign_approve(uuid, text, text, bigint),
    message.campaign_control(uuid, text, bigint), message.campaign_take(boolean),
    message.campaign_made(uuid, uuid, uuid), message.campaign_health(uuid, int) TO message_write;

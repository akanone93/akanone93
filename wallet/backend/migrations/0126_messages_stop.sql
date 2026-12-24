-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- A stop reaches calls that are under way (MSG-063): their answer is recorded as it is, no
-- further attempt follows it, and one with an unknown outcome is not repeated by itself.
CREATE OR REPLACE FUNCTION message.campaign_control(p_id uuid, p_to text, p_version bigint)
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
    -- What may have left and has no clear answer is never handed over again by itself.
    IF p_to IN ('paused', 'stopped') THEN
        FOR v_id IN SELECT m.id FROM message.message m WHERE m.campaign_id = p_id
            AND m.state IN ('queued', 'sent') ORDER BY m.id FOR UPDATE
        LOOP
            UPDATE message.delivery d SET state = 'failed', reason = 'unclear'
            WHERE d.message_id = v_id AND d.state = 'queued' AND d.asked > 0;
            PERFORM message.settle(v_id);
        END LOOP;
    END IF;
    IF p_to = 'stopped' THEN
        UPDATE message.recipient r SET state = 'skipped'
        WHERE r.campaign_id = p_id AND r.state IN ('pending', 'taken');
        FOR v_id IN SELECT m.id FROM message.message m WHERE m.campaign_id = p_id
            AND m.state IN ('queued', 'sent') ORDER BY m.id FOR UPDATE
        LOOP
            UPDATE message.delivery d SET state = 'skipped', reason = 'campaign_stopped'
            WHERE d.message_id = v_id AND d.state = 'queued' AND NOT d.called;
            PERFORM message.settle(v_id);
        END LOOP;
    END IF;
    RETURN 'done';
END $$;
CREATE OR REPLACE FUNCTION message.outcome(
    p_message uuid, p_channel text, p_number int, p_claim int, p_outcome text,
    p_provider text, p_reference text, p_hash bytea, p_pause bigint, p_tries int,
    p_providers int) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d message.delivery%ROWTYPE;
    v_next int;
    v_campaign text;
BEGIN
    PERFORM FROM message.message m WHERE m.id = p_message FOR UPDATE;
    SELECT o.* INTO d FROM message.delivery o
    WHERE o.message_id = p_message AND o.channel = p_channel AND o.number = p_number
    FOR UPDATE;
    IF d.state <> 'queued' OR d.claim <> p_claim THEN
        RETURN '';
    END IF;
    SELECT c.state INTO v_campaign FROM message.message m
    JOIN message.campaign c ON c.id = m.campaign_id WHERE m.id = p_message;
    IF p_outcome <> 'accepted' AND (v_campaign = 'stopped'
            OR (v_campaign = 'paused' AND p_outcome = 'unclear')) THEN
        -- A call that was under way at a stop: its answer is kept, and nothing follows it.
        UPDATE message.delivery o SET state = 'failed', reason = p_outcome,
            provider = p_provider
        WHERE o.message_id = p_message AND o.channel = p_channel AND o.number = p_number;
        RETURN message.settle(p_message);
    END IF;
    IF p_outcome = 'accepted' THEN
        UPDATE message.delivery o SET state = 'handed_over', provider = p_provider,
            provider_ref = p_reference, rendered_hash = p_hash,
            handed_over_at = transaction_timestamp()
        WHERE o.message_id = p_message AND o.channel = p_channel AND o.number = p_number;
    ELSIF p_outcome = 'unclear' AND d.asked < 3 THEN
        UPDATE message.delivery o SET asked = o.asked + 1, provider = p_provider,
            due_at = transaction_timestamp() + make_interval(secs => p_pause * (2 ^ d.asked))
        WHERE o.message_id = p_message AND o.channel = p_channel AND o.number = p_number;
        RETURN '';
    ELSIF p_outcome IN ('party_deceased', 'party_erased', 'party_closed', 'unrenderable',
            'no_consent', 'switched_off', 'offer_limit', 'budget_exhausted', 'no_address',
            'email_unconfirmed', 'campaign_stopped') THEN
        UPDATE message.delivery o SET state = 'skipped', reason = p_outcome
        WHERE o.message_id = p_message AND o.channel = p_channel AND o.number = p_number;
    ELSE
        UPDATE message.delivery o SET state = 'failed', reason = p_outcome,
            provider = p_provider
        WHERE o.message_id = p_message AND o.channel = p_channel AND o.number = p_number;
        -- A provider that refuses, or that stays unclear, is left for the next one.
        v_next := CASE WHEN p_outcome IN ('refused', 'unclear', 'domain_not_authenticated')
            THEN (d.try / p_tries + 1) * p_tries ELSE d.try + 1 END;
        PERFORM message.next_attempt(d, v_next, p_tries * p_providers, p_pause);
    END IF;
    RETURN message.settle(p_message);
END $$;

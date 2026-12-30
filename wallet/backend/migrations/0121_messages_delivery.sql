-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Hand-over to providers, their reports, and one-time codes. A message row is locked before
-- its deliveries are changed.

-- Takes one delivery that is due. Until the lease ends nobody else takes it; a take that finds
-- it called before has to ask the provider for the state first.
CREATE FUNCTION message.claim(p_lease bigint) RETURNS TABLE (
    message_id uuid, channel text, number int, try int, claim int, was_called boolean,
    party_id uuid, template_key text, topic text, closure boolean, language text,
    release text, sealed bytea, resend boolean, previous boolean)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    d message.delivery%ROWTYPE;
BEGIN
    SELECT o.* INTO d
    FROM message.delivery o JOIN message.message m ON m.id = o.message_id
    WHERE o.state = 'queued' AND o.due_at <= transaction_timestamp()
        AND o.expires_at > transaction_timestamp()
        -- Nothing of a campaign that is paused, stopped or not released goes out.
        AND (m.campaign_id IS NULL OR EXISTS (SELECT FROM message.campaign c
            WHERE c.id = m.campaign_id AND c.state IN ('trial', 'running')))
        -- In the order of the events of one person and subject, on each channel.
        AND NOT EXISTS (
            SELECT FROM message.message e JOIN message.delivery w ON w.message_id = e.id
            WHERE m.subject <> '' AND e.party_id = m.party_id AND e.subject = m.subject
                AND (e.happened, e.id) < (m.happened, m.id) AND w.channel = o.channel
                AND w.state = 'queued' AND NOT w.resend
                AND w.expires_at > transaction_timestamp()
                AND (NOT w.fallback OR w.called OR w.due_at <= transaction_timestamp()))
    -- Bulk gives way to everything else.
    ORDER BY m.campaign_id IS NOT NULL, array_position(ARRAY['security', 'money', 'service', 'offers'], m.topic),
        o.due_at, m.happened, m.id
    LIMIT 1 FOR UPDATE OF o SKIP LOCKED;
    IF NOT FOUND THEN
        RETURN;
    END IF;
    UPDATE message.delivery o SET claim = o.claim + 1, called = true,
        due_at = transaction_timestamp() + make_interval(secs => p_lease)
    WHERE o.message_id = d.message_id AND o.channel = d.channel AND o.number = d.number;
    RETURN QUERY SELECT d.message_id, d.channel, d.number, d.try, d.claim + 1, d.called,
        m.party_id, m.template_key, m.topic, m.closure, m.language, m.release, m.sealed, d.resend,
        d.previous
    FROM message.message m WHERE m.id = d.message_id;
END $$;

-- The next attempt after a failed one, with the same or the next provider; where none is left,
-- a waiting SMS of a push goes at once.
CREATE FUNCTION message.next_attempt(d message.delivery, p_try int, p_limit int, p_pause bigint)
RETURNS void LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT d.resend AND NOT EXISTS (SELECT FROM message.message m
            WHERE m.id = d.message_id AND m.state IN ('queued', 'sent')) THEN
        RETURN;
    END IF;
    IF p_try < p_limit THEN
        INSERT INTO message.delivery (message_id, channel, number, try, resend, due_at,
            expires_at, previous)
        SELECT d.message_id, d.channel, max(o.number) + 1, p_try, d.resend,
            transaction_timestamp() + make_interval(secs => p_pause * (2 ^ least(d.try, 6))),
            d.expires_at, d.previous
        FROM message.delivery o
        WHERE o.message_id = d.message_id AND o.channel = d.channel;
    ELSIF d.channel = 'push' THEN
        UPDATE message.delivery o SET due_at = transaction_timestamp()
        WHERE o.message_id = d.message_id AND o.state = 'queued' AND o.fallback;
    END IF;
END $$;

-- What a provider answered to the holder of a claim; a later claim makes it void. Returns what
-- has newly happened to the message.
CREATE FUNCTION message.outcome(
    p_message uuid, p_channel text, p_number int, p_claim int, p_outcome text,
    p_provider text, p_reference text, p_hash bytea, p_pause bigint, p_tries int,
    p_providers int) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d message.delivery%ROWTYPE;
    v_next int;
BEGIN
    PERFORM FROM message.message m WHERE m.id = p_message FOR UPDATE;
    SELECT o.* INTO d FROM message.delivery o
    WHERE o.message_id = p_message AND o.channel = p_channel AND o.number = p_number
    FOR UPDATE;
    IF d.state <> 'queued' OR d.claim <> p_claim THEN
        RETURN '';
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
            'email_unconfirmed') THEN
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

-- A report of a provider on its own reference. Unknown, repeated and late reports change
-- nothing. A push counts as delivered only when the app says so.
CREATE FUNCTION message.receipt(
    p_provider text, p_reference text, p_delivered boolean, p_pause bigint, p_tries int,
    p_providers int[]) RETURNS TABLE (message_id uuid, channel text, word text)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    d message.delivery%ROWTYPE;
BEGIN
    SELECT o.* INTO d FROM message.delivery o
    WHERE o.provider = p_provider AND o.provider_ref = p_reference;
    IF NOT FOUND THEN
        RETURN;
    END IF;
    PERFORM FROM message.message m WHERE m.id = d.message_id FOR UPDATE;
    SELECT o.* INTO d FROM message.delivery o
    WHERE o.provider = p_provider AND o.provider_ref = p_reference FOR UPDATE;
    IF d.state <> 'handed_over' OR (p_delivered AND d.channel = 'push') THEN
        RETURN;
    END IF;
    UPDATE message.delivery o SET
        state = CASE WHEN p_delivered THEN 'delivered' ELSE 'failed' END,
        reason = CASE WHEN p_delivered THEN NULL ELSE 'reported' END,
        delivered_at = CASE WHEN p_delivered THEN transaction_timestamp() END
    WHERE o.provider = p_provider AND o.provider_ref = p_reference;
    IF NOT p_delivered THEN
        PERFORM message.next_attempt(d, (d.try / p_tries + 1) * p_tries,
            p_tries * p_providers[array_position(ARRAY['push', 'sms', 'email', 'voice'],
                d.channel)], p_pause);
    END IF;
    RETURN QUERY SELECT d.message_id, d.channel, message.settle(d.message_id);
END $$;

-- The app of the owner showed the push: it is delivered and no SMS follows. NULL for a message
-- of somebody else.
CREATE FUNCTION message.shown(p_message uuid, p_party uuid) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM message.message m WHERE m.id = p_message AND m.party_id = p_party FOR UPDATE;
    IF NOT FOUND THEN
        RETURN NULL;
    END IF;
    UPDATE message.delivery o SET state = 'delivered', delivered_at = transaction_timestamp()
    WHERE o.message_id = p_message AND o.channel = 'push'
        AND (o.state = 'handed_over' OR (o.state = 'queued' AND o.called));
    IF NOT FOUND THEN
        RETURN '';
    END IF;
    UPDATE message.delivery o SET state = 'skipped', reason = 'push_shown'
    WHERE o.message_id = p_message AND o.state = 'queued' AND o.fallback;
    RETURN message.settle(p_message);
END $$;

-- Ends what is too old to go out; the inbox copy stays.
CREATE FUNCTION message.expire() RETURNS int
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_id uuid;
    v_count int := 0;
BEGIN
    FOR v_id IN SELECT DISTINCT o.message_id FROM message.delivery o
        WHERE o.state IN ('queued', 'handed_over') AND o.expires_at <= transaction_timestamp()
        ORDER BY o.message_id LIMIT 100
    LOOP
        PERFORM FROM message.message m WHERE m.id = v_id FOR UPDATE;
        UPDATE message.delivery o SET state = 'expired'
        WHERE o.message_id = v_id AND o.state IN ('queued', 'handed_over')
            AND o.expires_at <= transaction_timestamp();
        PERFORM message.settle(v_id);
        v_count := v_count + 1;
    END LOOP;
    RETURN v_count;
END $$;

-- Codes asked for one number, by the keyed hash of it.
CREATE TABLE message.code_counter (
    destination bytea NOT NULL,
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL
);
CREATE INDEX code_counter_destination ON message.code_counter (destination, at);
SELECT kit.keep('message.code_counter', 'history');

-- One request for a code; neither the code nor the number is here.
CREATE TABLE message.code_send (
    key text PRIMARY KEY,
    content bytea NOT NULL,
    record uuid NOT NULL,
    state text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'done', 'failed')),
    cause_id uuid NOT NULL
);
SELECT kit.keep('message.code_send', 'state');

-- The limit for one number, whoever asks, and the key of the request.
CREATE FUNCTION message.take_code(
    p_key text, p_content bytea, p_record uuid, p_destination bytea, p_short int, p_day int)
RETURNS TABLE (word text, record uuid, retry_at bigint)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    s message.code_send%ROWTYPE;
    v_retry timestamptz;
BEGIN
    PERFORM pg_advisory_xact_lock(7400, hashtext(encode(p_destination, 'hex')));
    SELECT c.* INTO s FROM message.code_send c WHERE c.key = p_key;
    IF FOUND THEN
        RETURN QUERY SELECT CASE WHEN s.content = p_content THEN s.state ELSE 'reused' END,
            s.record, 0::bigint;
        RETURN;
    END IF;
    SELECT max(t.until) INTO v_retry FROM (
        (SELECT c.at + interval '10 minutes' AS until FROM message.code_counter c
         WHERE c.destination = p_destination
            AND c.at > transaction_timestamp() - interval '10 minutes'
         ORDER BY c.at DESC OFFSET p_short - 1 LIMIT 1)
        UNION ALL
        (SELECT c.at + interval '24 hours' FROM message.code_counter c
         WHERE c.destination = p_destination
            AND c.at > transaction_timestamp() - interval '24 hours'
         ORDER BY c.at DESC OFFSET p_day - 1 LIMIT 1)) AS t;
    IF v_retry IS NOT NULL THEN
        RETURN QUERY SELECT 'limit'::text, p_record,
            (extract(epoch FROM v_retry) * 1000)::bigint;
        RETURN;
    END IF;
    INSERT INTO message.code_counter (destination) VALUES (p_destination);
    INSERT INTO message.code_send (key, content, record) VALUES (p_key, p_content, p_record);
    RETURN QUERY SELECT 'new'::text, p_record, 0::bigint;
END $$;

REVOKE ALL ON FUNCTION message.claim(bigint),
    message.next_attempt(message.delivery, int, int, bigint),
    message.outcome(uuid, text, int, int, text, text, text, bytea, bigint, int, int),
    message.receipt(text, text, boolean, bigint, int, int[]), message.shown(uuid, uuid),
    message.expire(), message.take_code(text, bytea, uuid, bytea, int, int) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION message.claim(bigint),
    message.next_attempt(message.delivery, int, int, bigint),
    message.outcome(uuid, text, int, int, text, text, text, bytea, bigint, int, int),
    message.receipt(text, text, boolean, bigint, int, int[]), message.shown(uuid, uuid),
    message.expire(), message.take_code(text, bytea, uuid, bytea, int, int) TO message_write;

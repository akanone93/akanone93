-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Schema and roles. Each table that follows is registered with kit.keep, which
-- gives the rights of the roles; rules that protect money are constraints here.

SELECT kit.add_module('message');
SELECT kit.add_part('message', '{message}', '{}');

-- A message is the inbox copy. It holds keys, party IDs and sealed values, never a name,
-- number or address.
CREATE TABLE message.message (
    id uuid PRIMARY KEY,
    origin text NOT NULL,
    content bytea NOT NULL,
    party_id uuid NOT NULL,
    template_key text NOT NULL,
    subject text NOT NULL,
    topic text NOT NULL CHECK (topic IN ('security', 'money', 'service', 'offers')),
    category text NOT NULL,
    closure boolean NOT NULL,
    language text NOT NULL,
    release text NOT NULL,
    sealed bytea NOT NULL,
    happened bigint NOT NULL,
    state text NOT NULL DEFAULT 'created' CHECK (state IN
        ('created', 'queued', 'sent', 'delivered', 'failed', 'expired', 'read')),
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    expires_at timestamptz NOT NULL,
    read_at timestamptz,
    campaign_id uuid,
    -- The content is removed: erasure or the end of retention.
    removed_at timestamptz,
    cause_id uuid NOT NULL,
    UNIQUE (origin, party_id, template_key)
);
CREATE INDEX message_order ON message.message (party_id, subject, happened, id);
SELECT kit.keep('message.message', 'state');

CREATE TABLE message.delivery (
    message_id uuid NOT NULL REFERENCES message.message (id),
    channel text NOT NULL CHECK (channel IN ('push', 'sms', 'email', 'voice')),
    number int NOT NULL CHECK (number > 0),
    try int NOT NULL CHECK (try >= 0),
    state text NOT NULL DEFAULT 'queued' CHECK (state IN
        ('queued', 'handed_over', 'delivered', 'failed', 'expired', 'skipped')),
    fallback boolean NOT NULL DEFAULT false,
    -- To the address before a change of it.
    previous boolean NOT NULL DEFAULT false,
    resend boolean NOT NULL DEFAULT false,
    resend_key text UNIQUE,
    due_at timestamptz NOT NULL,
    expires_at timestamptz NOT NULL,
    claim int NOT NULL DEFAULT 0,
    called boolean NOT NULL DEFAULT false,
    asked int NOT NULL DEFAULT 0,
    provider text,
    provider_ref text,
    rendered_hash bytea,
    reason text,
    handed_over_at timestamptz,
    delivered_at timestamptz,
    cause_id uuid NOT NULL,
    PRIMARY KEY (message_id, channel, number),
    CHECK (state <> 'handed_over' OR (provider IS NOT NULL AND provider_ref IS NOT NULL))
);
CREATE UNIQUE INDEX delivery_reference ON message.delivery (provider, provider_ref)
    WHERE provider_ref IS NOT NULL;
CREATE INDEX delivery_due ON message.delivery (due_at) WHERE state = 'queued';
CREATE INDEX delivery_open ON message.delivery (expires_at)
    WHERE state IN ('queued', 'handed_over');
CREATE INDEX delivery_resends ON message.delivery (message_id, handed_over_at) WHERE resend;
SELECT kit.keep('message.delivery', 'state');

-- Why nothing was made of a rule: a fault of a text or value, or a closed party.
CREATE TABLE message.withheld (
    origin text NOT NULL,
    party_id uuid NOT NULL,
    template_key text NOT NULL,
    reason text NOT NULL,
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL,
    PRIMARY KEY (origin, party_id, template_key)
);
SELECT kit.keep('message.withheld', 'history');

CREATE FUNCTION message.guard_message() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'created' THEN
            RAISE EXCEPTION 'a message begins created' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (NEW.id, NEW.origin, NEW.content, NEW.party_id, NEW.template_key, NEW.subject,
           NEW.topic, NEW.language, NEW.release, NEW.happened, NEW.created_at, NEW.expires_at,
           NEW.campaign_id)
        IS DISTINCT FROM
          (OLD.id, OLD.origin, OLD.content, OLD.party_id, OLD.template_key, OLD.subject,
           OLD.topic, OLD.language, OLD.release, OLD.happened, OLD.created_at, OLD.expires_at,
           OLD.campaign_id)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
            ('created', 'queued'), ('queued', 'sent'), ('queued', 'failed'),
            ('queued', 'expired'), ('sent', 'delivered'), ('sent', 'failed'),
            ('sent', 'expired'), ('sent', 'read'), ('delivered', 'read'),
            ('failed', 'read'), ('expired', 'read')))
        -- The values only ever go away, and a first reading stays.
        OR (NEW.sealed <> OLD.sealed AND (NEW.sealed <> '' OR NEW.removed_at IS NULL))
        OR (OLD.removed_at IS NOT NULL AND NEW.removed_at IS DISTINCT FROM OLD.removed_at)
        OR (OLD.read_at IS NOT NULL AND NEW.read_at IS DISTINCT FROM OLD.read_at) THEN
        RAISE EXCEPTION 'change of a message not drawn' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON message.message
    FOR EACH ROW EXECUTE FUNCTION message.guard_message();

CREATE FUNCTION message.guard_delivery() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
        ('queued', 'handed_over'), ('queued', 'delivered'), ('queued', 'failed'),
        ('queued', 'expired'), ('queued', 'skipped'), ('handed_over', 'delivered'),
        ('handed_over', 'failed'), ('handed_over', 'expired'))
        OR (NEW.message_id, NEW.channel, NEW.number, NEW.expires_at)
            IS DISTINCT FROM (OLD.message_id, OLD.channel, OLD.number, OLD.expires_at) THEN
        RAISE EXCEPTION 'change of a delivery not drawn' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard BEFORE UPDATE ON message.delivery
    FOR EACH ROW EXECUTE FUNCTION message.guard_delivery();

-- Moves a message forward as its deliveries say and names what has newly happened:
-- 'delivered', 'failed', 'expired' or nothing.
CREATE FUNCTION message.settle(p_id uuid) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_state text;
    v_end text;
BEGIN
    SELECT m.state INTO v_state FROM message.message m WHERE m.id = p_id FOR UPDATE;
    IF v_state NOT IN ('queued', 'sent') THEN
        RETURN '';
    END IF;
    IF NOT EXISTS (SELECT FROM message.delivery d WHERE d.message_id = p_id) THEN
        v_end := 'delivered';
    ELSIF EXISTS (SELECT FROM message.delivery d
                  WHERE d.message_id = p_id AND d.state = 'delivered') THEN
        v_end := 'delivered';
    ELSIF EXISTS (SELECT FROM message.delivery d
                  WHERE d.message_id = p_id AND d.state = 'handed_over') THEN
        UPDATE message.message SET state = 'sent' WHERE id = p_id AND state = 'queued';
        RETURN '';
    ELSIF EXISTS (SELECT FROM message.delivery d
                  WHERE d.message_id = p_id AND d.state = 'queued') THEN
        RETURN '';
    ELSIF EXISTS (SELECT FROM message.delivery d
                  WHERE d.message_id = p_id AND d.state = 'expired') THEN
        v_end := 'expired';
    ELSE
        v_end := 'failed';
    END IF;
    IF v_end = 'delivered' THEN
        UPDATE message.message SET state = 'sent' WHERE id = p_id AND state = 'queued';
    END IF;
    UPDATE message.message SET state = v_end WHERE id = p_id;
    RETURN v_end;
END $$;
REVOKE ALL ON FUNCTION message.settle(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION message.settle(uuid) TO message_write;

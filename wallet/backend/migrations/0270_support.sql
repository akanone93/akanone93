-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Support: help feedback, searches without result, conversations, their messages and files, and
-- the queue of the external desk. Texts, notes and file parts are stored sealed.
-- Classes of advisory locks: 7500 the conversations of one owner, 7501 one key.

SELECT kit.add_module('support');
SELECT kit.add_part('support', '{support}', '{}');

CREATE TABLE support.article_feedback (
    article text NOT NULL,
    version integer NOT NULL CHECK (version > 0),
    party_id uuid NOT NULL,
    language text NOT NULL,
    helped boolean NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (article, version, party_id));
SELECT kit.keep('support.article_feedback', 'state');

CREATE TABLE support.search_miss (
    language text NOT NULL,
    day date NOT NULL,
    -- No digit, address or link can be stored.
    query text NOT NULL CHECK (char_length(query) BETWEEN 1 AND 100
        AND query !~ '[[:digit:]@/]' AND query !~* 'www\.'),
    count integer NOT NULL DEFAULT 1 CHECK (count > 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (language, day, query));
SELECT kit.keep('support.search_miss', 'state');

CREATE FUNCTION support.forget_answers() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE support.request SET answer = NULL WHERE subject = OLD.id AND answer IS NOT NULL;
    RETURN OLD;
END;
$$;

CREATE TABLE support.conversation (
    id uuid PRIMARY KEY,
    owner text NOT NULL CHECK (owner <> ''),
    party_id uuid NOT NULL,
    state text NOT NULL CHECK (state IN
        ('open', 'waiting_staff', 'waiting_customer', 'solved', 'closed')),
    channel text NOT NULL CHECK (channel IN ('app', 'ussd', 'business')),
    language text NOT NULL,
    team text NOT NULL CHECK (team <> ''),
    assignee text,
    claimed_at timestamptz,
    context text NOT NULL,
    last_seq integer NOT NULL DEFAULT 0 CHECK (last_seq >= 0),
    created_at timestamptz NOT NULL,
    waiting_since timestamptz,
    first_answered_at timestamptz,
    solved_at timestamptz,
    etag bigint NOT NULL DEFAULT 1,
    external_ref text,
    desk_position bigint NOT NULL DEFAULT 0,
    cause_id uuid NOT NULL,
    CHECK ((assignee IS NULL) = (claimed_at IS NULL)),
    CHECK (state <> 'solved' OR solved_at IS NOT NULL));
CREATE INDEX conversation_owner ON support.conversation (owner, id DESC);
CREATE INDEX conversation_team ON support.conversation (team, id DESC);
CREATE INDEX conversation_party ON support.conversation (party_id, id DESC);
CREATE INDEX conversation_idle ON support.conversation (waiting_since)
    WHERE state = 'waiting_customer';
CREATE INDEX conversation_solved ON support.conversation (solved_at) WHERE state = 'solved';
CREATE INDEX conversation_claimed ON support.conversation (claimed_at) WHERE assignee IS NOT NULL;
CREATE INDEX conversation_answered ON support.conversation (team, first_answered_at DESC)
    WHERE first_answered_at IS NOT NULL;
CREATE UNIQUE INDEX conversation_ticket ON support.conversation (external_ref);
SELECT kit.keep('support.conversation', 'state');
CREATE TRIGGER forget_answers AFTER DELETE ON support.conversation
    FOR EACH ROW EXECUTE FUNCTION support.forget_answers();

CREATE FUNCTION support.guard_conversation() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'open' THEN
            RAISE EXCEPTION 'a conversation begins open' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.owner, NEW.party_id, NEW.channel, NEW.language, NEW.context, NEW.created_at)
        IS DISTINCT FROM
        (OLD.owner, OLD.party_id, OLD.channel, OLD.language, OLD.context, OLD.created_at) THEN
        RAISE EXCEPTION 'whose a conversation is and how it began stay'
            USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
        ('open', 'waiting_staff'), ('waiting_staff', 'waiting_customer'),
        ('waiting_customer', 'waiting_staff'), ('waiting_staff', 'solved'),
        ('waiting_customer', 'solved'), ('solved', 'waiting_staff'), ('solved', 'closed')) THEN
        RAISE EXCEPTION 'a conversation does not go from % to %', OLD.state, NEW.state
            USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON support.conversation
    FOR EACH ROW EXECUTE FUNCTION support.guard_conversation();

-- A conversation is made only here, so that the limit of open ones holds also for two at once.
CREATE FUNCTION support.start(
    p_id uuid, p_owner text, p_party uuid, p_channel text, p_language text, p_team text,
    p_context text, p_limit bigint
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7500, hashtext(p_owner));
    IF (SELECT count(*) FROM support.conversation AS c WHERE c.owner = p_owner
            AND c.state IN ('open', 'waiting_staff', 'waiting_customer')) >= p_limit THEN
        RETURN 'too_many';
    END IF;
    INSERT INTO support.conversation
        (id, owner, party_id, state, channel, language, team, context, created_at)
    VALUES (p_id, p_owner, p_party, 'open', p_channel, p_language, p_team, p_context,
        date_trunc('milliseconds', transaction_timestamp()));
    RETURN 'done';
END;
$$;
REVOKE INSERT ON support.conversation FROM support_write;
GRANT EXECUTE ON FUNCTION support.start(uuid, text, uuid, text, text, text, text,
    bigint) TO support_write;

CREATE TABLE support.attachment (
    id uuid PRIMARY KEY,
    conversation_id uuid NOT NULL REFERENCES support.conversation (id),
    upload_key uuid NOT NULL,
    kind text CHECK (kind IN ('file', 'voice')),
    media text CHECK (media IN ('jpeg', 'png', 'pdf', 'ogg')),
    size bigint CHECK (size > 0),
    sha256 bytea CHECK (octet_length(sha256) = 32),
    scan text NOT NULL CHECK (scan IN ('uploading', 'checking', 'clean', 'rejected')),
    scanned_sha256 bytea,
    started_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    completed_at timestamptz,
    asked_at timestamptz,
    alerted_at timestamptz,
    told_at timestamptz,
    finding text CHECK (finding IN ('infected', 'unreadable', 'too_large')),
    cause_id uuid NOT NULL,
    UNIQUE (conversation_id, upload_key),
    -- Clean only for exactly the content that was received.
    CHECK (scan <> 'clean' OR (scanned_sha256 IS NOT DISTINCT FROM sha256
        AND completed_at IS NOT NULL)),
    CHECK (scan = 'uploading' OR scan = 'rejected'
        OR (kind IS NOT NULL AND media IS NOT NULL AND sha256 IS NOT NULL)));
CREATE INDEX attachment_checking ON support.attachment (asked_at NULLS FIRST)
    WHERE scan = 'checking';
CREATE INDEX attachment_uploading ON support.attachment (started_at) WHERE scan = 'uploading';
CREATE INDEX attachment_untold ON support.attachment (completed_at)
    WHERE scan = 'rejected' AND told_at IS NULL AND completed_at IS NOT NULL;
SELECT kit.keep('support.attachment', 'state');

CREATE FUNCTION support.guard_attachment() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.scan <> 'uploading' THEN
            RAISE EXCEPTION 'a file begins uploading' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.scan <> OLD.scan AND (OLD.scan, NEW.scan) NOT IN (
        ('uploading', 'checking'), ('uploading', 'rejected'),
        ('checking', 'clean'), ('checking', 'rejected')) THEN
        RAISE EXCEPTION 'a file does not go from % to %', OLD.scan, NEW.scan
            USING ERRCODE = 'WC003';
    ELSIF OLD.scan <> 'uploading' AND (NEW.sha256, NEW.media, NEW.size, NEW.conversation_id)
        IS DISTINCT FROM (OLD.sha256, OLD.media, OLD.size, OLD.conversation_id) THEN
        RAISE EXCEPTION 'a received file stays as it is' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON support.attachment
    FOR EACH ROW EXECUTE FUNCTION support.guard_attachment();

-- The parts of a file, sealed: the quarantine and the store of the file.
CREATE TABLE support.part (
    attachment_id uuid NOT NULL REFERENCES support.attachment (id),
    position integer NOT NULL CHECK (position BETWEEN 0 AND 31),
    id uuid NOT NULL,
    bytes integer NOT NULL CHECK (bytes BETWEEN 1 AND 1048576),
    content bytea NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (attachment_id, position));
SELECT kit.keep('support.part', 'passing');

CREATE FUNCTION support.guard_part() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'UPDATE' OR (TG_OP = 'INSERT' AND NOT EXISTS (
            SELECT 1 FROM support.attachment AS a
            WHERE a.id = NEW.attachment_id AND a.scan = 'uploading')) THEN
        RAISE EXCEPTION 'a received file stays as it is' USING ERRCODE = 'WC003';
    END IF;
    IF TG_OP = 'DELETE' THEN
        IF EXISTS (SELECT 1 FROM support.attachment AS a
                WHERE a.id = OLD.attachment_id AND a.scan IN ('checking', 'clean')) THEN
            RAISE EXCEPTION 'only a refused file is deleted' USING ERRCODE = 'WC003';
        END IF;
        RETURN OLD;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE OR DELETE ON support.part
    FOR EACH ROW EXECUTE FUNCTION support.guard_part();

CREATE TABLE support.message (
    conversation_id uuid NOT NULL REFERENCES support.conversation (id),
    seq integer NOT NULL CHECK (seq > 0),
    id uuid NOT NULL,
    author text NOT NULL CHECK (author IN ('customer', 'staff', 'assistant', 'system')),
    body bytea,
    attachment_id uuid REFERENCES support.attachment (id),
    created_at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (conversation_id, seq),
    CHECK (body IS NOT NULL OR attachment_id IS NOT NULL));
SELECT kit.keep('support.message', 'history');

CREATE FUNCTION support.guard_message() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM support.conversation AS c WHERE c.id = NEW.conversation_id
            AND c.state IN ('open', 'waiting_staff', 'waiting_customer')) THEN
        RAISE EXCEPTION 'only an open conversation takes a message' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON support.message
    FOR EACH ROW EXECUTE FUNCTION support.guard_message();

CREATE TABLE support.handover (
    id uuid PRIMARY KEY,
    conversation_id uuid NOT NULL REFERENCES support.conversation (id),
    from_team text NOT NULL,
    to_team text NOT NULL CHECK (to_team <> from_team),
    staff text NOT NULL,
    note bytea NOT NULL,
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL
);
CREATE INDEX handover_conversation ON support.handover (conversation_id, at);
SELECT kit.keep('support.handover', 'history');

-- One answer for each key, and for each part of a file.
CREATE TABLE support.request (
    caller text NOT NULL,
    operation text NOT NULL CHECK (operation ~ '^[A-Za-z]{1,40}$'),
    key uuid NOT NULL,
    part integer NOT NULL,
    -- A keyed hash of the request: no text of a person stands here.
    content bytea NOT NULL CHECK (octet_length(content) = 32),
    -- Empty once the case or conversation that it holds words of is deleted; the key stays, so
    -- that a repeat still has no second effect.
    answer bytea,
    subject uuid,
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, operation, key, part),
    CHECK (answer IS NOT NULL OR subject IS NOT NULL));
CREATE INDEX request_subject ON support.request (subject) WHERE answer IS NOT NULL;
SELECT kit.keep('support.request', 'state');
REVOKE UPDATE ON support.request FROM support_write;


-- Nobody else uses this key until the end of the transaction.
CREATE FUNCTION support.take_key(
    p_caller text, p_operation text, p_key uuid, p_part integer, p_content bytea,
    OUT outcome text, OUT first_answer bytea
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found support.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7501, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM support.request AS r WHERE r.caller = p_caller
        AND r.operation = p_operation AND r.key = p_key AND r.part = p_part;
    outcome := CASE WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content = p_content THEN 'SAME' ELSE 'KEY_REUSED' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END;
$$;
GRANT EXECUTE ON FUNCTION support.take_key(text, text, uuid, integer, bytea) TO support_write;

-- What still has to reach the external desk, in the order of each conversation.
CREATE TABLE support.desk_entry (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    conversation_id uuid NOT NULL REFERENCES support.conversation (id),
    kind text NOT NULL CHECK (kind IN ('create', 'add', 'close')),
    seq integer NOT NULL,
    queued_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    asked_at timestamptz,
    delivered_at timestamptz,
    alerted_at timestamptz,
    cause_id uuid NOT NULL
);
CREATE INDEX desk_waiting ON support.desk_entry (conversation_id, id)
    WHERE delivered_at IS NULL;
CREATE INDEX desk_late ON support.desk_entry (queued_at)
    WHERE delivered_at IS NULL AND alerted_at IS NULL;
SELECT kit.keep('support.desk_entry', 'state');

-- Each update of the desk takes effect once.
CREATE TABLE support.desk_update (
    conversation_id uuid NOT NULL REFERENCES support.conversation (id),
    update_ref text NOT NULL,
    position bigint NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (conversation_id, update_ref));
SELECT kit.keep('support.desk_update', 'history');

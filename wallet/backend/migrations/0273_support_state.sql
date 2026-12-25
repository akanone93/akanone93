-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Service notices (SUP-080, SUP-082), quality marks (SUP-083) and what the measures read
-- (SUP-088). Texts of notices are public.

CREATE TABLE support.service_notice (
    id uuid PRIMARY KEY,
    services text NOT NULL CHECK (services <> ''),
    channels text NOT NULL,
    from_at timestamptz NOT NULL,
    expected_until timestamptz NOT NULL CHECK (expected_until > from_at),
    state text NOT NULL DEFAULT 'published'
        CHECK (state IN ('published', 'over', 'withdrawn')),
    alerted_at timestamptz,
    cause_id uuid NOT NULL);
CREATE INDEX notice_open ON support.service_notice (from_at) WHERE state = 'published';
SELECT kit.keep('support.service_notice', 'state');

CREATE FUNCTION support.guard_notice() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (TG_OP = 'INSERT' AND NEW.state <> 'published')
        OR (TG_OP = 'UPDATE' AND OLD.state <> 'published') THEN
        RAISE EXCEPTION 'a notice that ended stays so' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON support.service_notice
    FOR EACH ROW EXECUTE FUNCTION support.guard_notice();

CREATE TABLE support.notice_text (
    notice_id uuid NOT NULL REFERENCES support.service_notice (id),
    language text NOT NULL,
    body text NOT NULL CHECK (body <> ''),
    cause_id uuid NOT NULL,
    PRIMARY KEY (notice_id, language));
SELECT kit.keep('support.notice_text', 'state');

CREATE FUNCTION support.guard_notice_text() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM support.service_notice AS n
        WHERE n.id = NEW.notice_id AND n.state = 'published' FOR SHARE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'the text of an ended notice stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON support.notice_text
    FOR EACH ROW EXECUTE FUNCTION support.guard_notice_text();

CREATE TABLE support.notice_watch (
    notice_id uuid NOT NULL REFERENCES support.service_notice (id),
    party_id uuid NOT NULL,
    told_at timestamptz,
    cause_id uuid NOT NULL,
    PRIMARY KEY (notice_id, party_id));
CREATE INDEX watch_untold ON support.notice_watch (notice_id) WHERE told_at IS NULL;
SELECT kit.keep('support.notice_watch', 'state');

-- Who has worked a conversation, so that nobody marks the own one.
CREATE TABLE support.worked (
    conversation_id uuid NOT NULL REFERENCES support.conversation (id),
    staff text NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (conversation_id, staff));
SELECT kit.keep('support.worked', 'history');

ALTER TABLE support.conversation ADD COLUMN reopened_at timestamptz;
CREATE INDEX conversation_created ON support.conversation (created_at);

CREATE FUNCTION support.note_work() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.assignee IS NOT NULL THEN
        INSERT INTO support.worked (conversation_id, staff) VALUES (NEW.id, NEW.assignee)
        ON CONFLICT DO NOTHING;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER note_work AFTER UPDATE OF assignee ON support.conversation
    FOR EACH ROW EXECUTE FUNCTION support.note_work();

CREATE FUNCTION support.note_reopened() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    NEW.reopened_at := transaction_timestamp();
    RETURN NEW;
END;
$$;
CREATE TRIGGER note_reopened BEFORE UPDATE OF state ON support.conversation
    FOR EACH ROW WHEN (OLD.state = 'solved' AND NEW.state = 'waiting_staff')
    EXECUTE FUNCTION support.note_reopened();

CREATE TABLE support.quality (
    conversation_id uuid PRIMARY KEY REFERENCES support.conversation (id),
    mark integer NOT NULL CHECK (mark BETWEEN 1 AND 5),
    reason text NOT NULL CHECK (reason <> ''),
    staff text NOT NULL,
    cause_id uuid NOT NULL);
SELECT kit.keep('support.quality', 'state');

CREATE FUNCTION support.guard_quality() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM support.conversation AS c WHERE c.id = NEW.conversation_id
            AND c.state IN ('solved', 'closed')) THEN
        RAISE EXCEPTION 'only a solved conversation is marked' USING ERRCODE = 'WC003';
    END IF;
    IF EXISTS (SELECT 1 FROM support.worked AS w WHERE w.conversation_id = NEW.conversation_id
            AND w.staff = NEW.staff) THEN
        RAISE EXCEPTION 'nobody marks the own conversation' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON support.quality
    FOR EACH ROW EXECUTE FUNCTION support.guard_quality();

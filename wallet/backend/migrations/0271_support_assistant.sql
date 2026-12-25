-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The automatic assistant (SUP-025..027). A conversation with the assistant waits for staff at
-- the same time, so that an assistant that stops never leaves a customer unanswered. It leaves
-- for good when a person is wanted or writes, and the database holds that.

ALTER TABLE support.conversation
    ADD COLUMN assistant boolean NOT NULL DEFAULT false,
    ADD COLUMN assistant_due timestamptz,
    ADD COLUMN assistant_asked_at timestamptz,
    ADD COLUMN not_helped integer NOT NULL DEFAULT 0 CHECK (not_helped >= 0),
    ADD COLUMN asker text,
    ADD CONSTRAINT assistant_stays_out CHECK (NOT assistant OR (not_helped < 2
        AND assignee IS NULL AND first_answered_at IS NULL AND asker IS NOT NULL)),
    ADD CONSTRAINT assistant_turn CHECK (assistant_due IS NULL OR assistant);
CREATE INDEX conversation_assistant ON support.conversation (assistant_due)
    WHERE assistant_due IS NOT NULL;

CREATE FUNCTION support.guard_assistant() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.assistant AND NOT OLD.assistant AND OLD.last_seq <> 0 THEN
        RAISE EXCEPTION 'the assistant joins only a new conversation' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.not_helped < OLD.not_helped THEN
        RAISE EXCEPTION 'a mark of not helped stays' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.not_helped >= 2 OR NEW.assignee IS NOT NULL OR NEW.first_answered_at IS NOT NULL
        OR NEW.team <> OLD.team OR NEW.state = 'closed' THEN
        NEW.assistant := false;
    END IF;
    IF NOT NEW.assistant THEN
        NEW.assistant_due := NULL;
        NEW.assistant_asked_at := NULL;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_assistant BEFORE UPDATE ON support.conversation
    FOR EACH ROW EXECUTE FUNCTION support.guard_assistant();

CREATE FUNCTION support.guard_assistant_message() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM support.conversation AS c
            WHERE c.id = NEW.conversation_id AND c.assistant) THEN
        RAISE EXCEPTION 'the assistant is not in this conversation' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_assistant BEFORE INSERT ON support.message
    FOR EACH ROW WHEN (NEW.author = 'assistant')
    EXECUTE FUNCTION support.guard_assistant_message();

-- A message of the customer is the turn of the assistant; a file is for a person to look at.
CREATE FUNCTION support.turn_of_assistant() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE support.conversation AS c SET
        assistant = NEW.attachment_id IS NULL,
        assistant_due = CASE WHEN NEW.attachment_id IS NULL THEN transaction_timestamp() END,
        assistant_asked_at = NULL
    WHERE c.id = NEW.conversation_id AND c.assistant;
    RETURN NEW;
END;
$$;
CREATE TRIGGER assistant_turn AFTER INSERT ON support.message
    FOR EACH ROW WHEN (NEW.author = 'customer')
    EXECUTE FUNCTION support.turn_of_assistant();

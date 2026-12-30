-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Tips (INS-061): each tip is offered once, and at most one new one in seven days. A dismissed
-- tip stays dismissed; its row still counts for the seven days.

CREATE TABLE insight.tip (
    party_id text NOT NULL,
    code text NOT NULL CHECK (code ~ '^tip\.[a-z_.]{1,80}$'),
    consent_no bigint NOT NULL,
    shown_on date NOT NULL,
    dismissed boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL,
    PRIMARY KEY (party_id, code)
);
SELECT kit.keep('insight.tip', 'passing');
CREATE TRIGGER a_consent BEFORE INSERT OR UPDATE ON insight.tip
    FOR EACH ROW EXECUTE FUNCTION insight.guard_consent();
ALTER TABLE insight.tip ENABLE ALWAYS TRIGGER a_consent;

CREATE FUNCTION insight.guard_tip() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM insight.tip AS t WHERE t.party_id = NEW.party_id
        AND t.shown_on > NEW.shown_on - 7) THEN
        RAISE EXCEPTION 'one new tip in seven days' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER b_guard BEFORE INSERT ON insight.tip
    FOR EACH ROW EXECUTE FUNCTION insight.guard_tip();
ALTER TABLE insight.tip ENABLE ALWAYS TRIGGER b_guard;

-- The one change of a tip: it is hidden, never shown again. False where the person was never
-- offered it. The consent is judged by the trigger of the table.
CREATE FUNCTION insight.hide_tip(p_party text, p_code text) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE insight.tip SET dismissed = true WHERE party_id = p_party AND code = p_code;
    RETURN FOUND;
END;
$$;
GRANT EXECUTE ON FUNCTION insight.hide_tip(text, text) TO insight_write;

CREATE OR REPLACE FUNCTION insight.erase(p_party text) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM insight.status AS s
    WHERE s.party_id = p_party AND s.state = 'erasing' FOR NO KEY UPDATE;
    IF NOT FOUND THEN
        RETURN false;
    END IF;
    DELETE FROM insight.request WHERE party_id = p_party;
    DELETE FROM insight.tip WHERE party_id = p_party;
    DELETE FROM insight.score_view WHERE party_id = p_party;
    DELETE FROM insight.forecast WHERE party_id = p_party;
    DELETE FROM insight.warning WHERE party_id = p_party;
    DELETE FROM insight.recurring WHERE party_id = p_party;
    DELETE FROM insight.budget_period WHERE party_id = p_party;
    DELETE FROM insight.budget WHERE party_id = p_party;
    DELETE FROM insight.part WHERE party_id = p_party;
    DELETE FROM insight.entry WHERE party_id = p_party;
    DELETE FROM insight.tally WHERE party_id = p_party;
    DELETE FROM insight.receiver_rule WHERE party_id = p_party;
    UPDATE insight.status SET state = 'off', erase_due_at = NULL, consent_record_id = NULL
    WHERE party_id = p_party;
    RETURN true;
END;
$$;

REVOKE UPDATE, DELETE ON insight.tip FROM insight_write;

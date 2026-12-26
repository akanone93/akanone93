-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Questions of a browser (identity.md §4.7, IDN-079, IDN-094): a question of a browser names
-- the browser and the place, and it ends with the session that asked it, so that the phone can
-- say that the computer did not finish it.

ALTER TABLE identity.question ADD COLUMN browser text CHECK (char_length(browser) BETWEEN 1 AND 200);
ALTER TABLE identity.question ADD COLUMN place text CHECK (char_length(place) BETWEEN 1 AND 200);
ALTER TABLE identity.question ADD CONSTRAINT question_of_browser CHECK (
    (channel = 'browser') = (browser IS NOT NULL AND place IS NOT NULL)
    AND (browser IS NULL) = (place IS NULL));

CREATE INDEX approval_by_session ON identity.approval (session_id) WHERE kind = 'request';

CREATE FUNCTION identity.cancel_requests() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO identity.approval_state (approval_id, state)
    SELECT a.id, 'cancelled' FROM identity.approval AS a
    WHERE a.session_id = NEW.id AND a.kind = 'request'
        AND (SELECT s.state FROM identity.approval_state AS s WHERE s.approval_id = a.id
            ORDER BY s.no DESC LIMIT 1) IN ('review', 'open', 'partial', 'granted');
    RETURN NULL;
END;
$$;
CREATE TRIGGER cancel_requests AFTER UPDATE OF state ON identity.session
    FOR EACH ROW WHEN (NEW.state = 'ended' AND OLD.state <> 'ended')
    EXECUTE FUNCTION identity.cancel_requests();
ALTER TABLE identity.session ENABLE ALWAYS TRIGGER cancel_requests;

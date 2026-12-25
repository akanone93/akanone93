-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Retention of complaints (SUP-086). `consent` decides when a case is old enough; here only a
-- closed case goes, and none of which the money is still unknown.

CREATE INDEX complaint_closed ON support.complaint (closed_at, id) WHERE state = 'closed';
CREATE INDEX notice_watch_party ON support.notice_watch (party_id) WHERE told_at IS NULL;

-- The kept answers of keys lose their words with the case.
CREATE TRIGGER forget_answers AFTER DELETE ON support.complaint
    FOR EACH ROW EXECUTE FUNCTION support.forget_answers();

-- True when the case is gone, also when it was before; false while it must be kept.
CREATE FUNCTION support.delete_complaint(p_id uuid) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM support.complaint AS c WHERE c.id = p_id FOR UPDATE;
    IF NOT FOUND THEN
        RETURN true;
    END IF;
    IF EXISTS (SELECT 1 FROM support.complaint AS c WHERE c.id = p_id AND c.state <> 'closed')
        OR EXISTS (SELECT 1 FROM support.compensation AS k
            WHERE k.complaint_id = p_id AND k.state = 'asked') THEN
        RETURN false;
    END IF;
    DELETE FROM support.case_outbox WHERE complaint_id = p_id;
    DELETE FROM support.case_statement WHERE subject_id = p_id;
    DELETE FROM support.case_step WHERE subject_id = p_id;
    DELETE FROM support.compensation WHERE complaint_id = p_id;
    DELETE FROM support.complaint WHERE id = p_id;
    RETURN true;
END;
$$;
GRANT EXECUTE ON FUNCTION support.delete_complaint(uuid) TO support_write;

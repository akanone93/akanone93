-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Lists and retention of disputes (SUP-051, SUP-086). `consent` decides when a case is old
-- enough; here only a closed one goes, and none of which money is still open.

CREATE INDEX dispute_listed ON support.dispute ((coalesce(new_due_at, due_at)), id);
CREATE INDEX dispute_own ON support.dispute (owner, (state IN ('decided', 'closed')), id DESC);
CREATE INDEX dispute_closed ON support.dispute (closed_at, id) WHERE state = 'closed';

-- The kept answers of keys lose their words with the dispute.
CREATE TRIGGER forget_answers AFTER DELETE ON support.dispute
    FOR EACH ROW EXECUTE FUNCTION support.forget_answers();

-- True when the dispute is gone, also when it was before; false while it must be kept.
CREATE FUNCTION support.delete_dispute(p_id uuid) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM support.dispute AS d WHERE d.id = p_id FOR UPDATE;
    IF NOT FOUND THEN
        RETURN true;
    END IF;
    IF EXISTS (SELECT 1 FROM support.dispute AS d WHERE d.id = p_id AND d.state <> 'closed')
        OR EXISTS (SELECT 1 FROM support.dispute_money AS m WHERE m.dispute_id = p_id
            AND (m.state = 'asked' OR (m.state = 'done' AND m.confirmed_at IS NULL)))
        -- A booked credit that is still to be taken back.
        OR EXISTS (SELECT 1 FROM support.dispute_money AS m WHERE m.dispute_id = p_id
            AND m.state = 'done' AND m.act IN ('provisional_credit', 'dispute_credit')
            AND NOT EXISTS (SELECT 1 FROM support.dispute_money AS t WHERE t.dispute_id = p_id
                AND t.state = 'done' AND t.act IN ('take_back_provisional', 'take_back_credit')
                AND t.amount = m.amount)) THEN
        RETURN false;
    END IF;
    DELETE FROM support.dispute_outbox WHERE dispute_id = p_id;
    DELETE FROM support.dispute_money WHERE dispute_id = p_id;
    DELETE FROM support.dispute_evidence WHERE dispute_id = p_id;
    DELETE FROM support.case_statement WHERE subject_id = p_id;
    DELETE FROM support.case_step WHERE subject_id = p_id;
    DELETE FROM support.dispute WHERE id = p_id;
    RETURN true;
END;
$$;
GRANT EXECUTE ON FUNCTION support.delete_dispute(uuid) TO support_write;

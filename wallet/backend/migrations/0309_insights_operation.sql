-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- The complete recalculation (INS-070): the history is read again from its beginning. What the
-- customer chose stays: corrected entries with their parts, rules for receivers, budgets and
-- the decisions on recurring payments. False where the consent of this number has ended.

CREATE FUNCTION insight.rebuild(p_party text, p_no bigint) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE insight.status SET state = 'building', cursor = NULL, synced_to = NULL
    WHERE party_id = p_party AND consent_no = p_no AND state IN ('building', 'ready');
    IF NOT FOUND THEN
        RETURN false;
    END IF;
    DELETE FROM insight.entry WHERE party_id = p_party AND source <> 'customer';
    RETURN true;
END;
$$;

GRANT EXECUTE ON FUNCTION insight.rebuild(text, bigint) TO insight_write;

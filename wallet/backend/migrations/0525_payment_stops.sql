-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A run that a stop order refused counts as no failure and pauses nothing (TRS-020).
CREATE OR REPLACE FUNCTION payment.close_run(p_run uuid, p_state text, p_reason text, p_pause_after int)
    RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_auto uuid;
BEGIN
    SELECT r.auto_id INTO v_auto FROM payment.auto_run r WHERE r.id = p_run;
    PERFORM 1 FROM payment.auto_pay a WHERE a.id = v_auto FOR NO KEY UPDATE;
    UPDATE payment.auto_run SET state = p_state, reason = p_reason
        WHERE id = p_run AND state IN ('noticed', 'submitted');
    IF NOT FOUND THEN
        RETURN false;
    END IF;
    IF p_state = 'paid' THEN
        UPDATE payment.auto_pay SET failures = 0 WHERE id = v_auto;
    ELSIF p_state = 'failed' AND p_reason NOT IN ('paused', 'cancelled', 'stopped') THEN
        UPDATE payment.auto_pay SET failures = failures + 1,
            state = CASE WHEN state = 'active'
                AND (failures + 1 >= p_pause_after OR p_reason = 'biller_stopped')
                THEN 'paused' ELSE state END
            WHERE id = v_auto;
    END IF;
    RETURN true;
END;
$$;

ALTER TABLE payment.auto_run DROP CONSTRAINT auto_run_answer_check;
ALTER TABLE payment.auto_run ADD CONSTRAINT auto_run_answer_check
    CHECK (answer IN ('unfunded', 'refused', 'stopped'));

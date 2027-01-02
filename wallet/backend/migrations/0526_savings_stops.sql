-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A run that a stop order refused counts as no failure and pauses nothing (TRS-020).
CREATE OR REPLACE FUNCTION savings.finish_run(
    p_rule uuid, p_key text, p_result text, p_reason text, p_movement uuid, p_limit bigint
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE savings.rule_run SET state = p_result, reason = p_reason, movement_id = p_movement
    WHERE rule_id = p_rule AND period_key = p_key AND state = 'claimed'
        AND (p_result <> 'skipped' OR sent_at IS NULL
            OR sent_at < transaction_timestamp() - interval '10 minutes');
    IF NOT FOUND THEN
        RETURN 'NONE';
    END IF;
    IF p_result = 'done' THEN
        UPDATE savings.rule SET failures = 0 WHERE id = p_rule AND state <> 'ended';
        RETURN 'DONE';
    END IF;
    IF p_reason = 'stopped' THEN
        RETURN 'DONE';
    END IF;
    UPDATE savings.rule SET failures = failures + 1 WHERE id = p_rule AND state <> 'ended';
    UPDATE savings.rule SET state = 'paused'
    WHERE id = p_rule AND state = 'active' AND failures >= p_limit;
    RETURN CASE WHEN FOUND THEN 'PAUSED' ELSE 'DONE' END;
END;
$$;

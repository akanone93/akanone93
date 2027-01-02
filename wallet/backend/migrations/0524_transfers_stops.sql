-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A run that a stop order refused counts as no failure and pauses nothing (TRS-020).
CREATE OR REPLACE FUNCTION transfer.end_run(p_id text, p_number integer, p_state text, p_reason text,
    p_movement text, p_pause_after integer, p_pause text)
RETURNS jsonb LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    s transfer.schedule;
    r transfer.schedule_run;
    paused boolean := false;
BEGIN
    SELECT * INTO s FROM transfer.schedule WHERE id = p_id FOR UPDATE;
    SELECT * INTO r FROM transfer.schedule_run WHERE schedule_id = p_id AND number = p_number
        FOR UPDATE;
    IF r.state IS NULL OR r.state IN ('done', 'failed', 'skipped')
        OR (r.state = 'due' AND p_state <> 'skipped') THEN
        RETURN jsonb_build_object('changed', false);
    END IF;
    UPDATE transfer.schedule_run SET state = p_state, reason = p_reason,
        movement_id = coalesce(movement_id, p_movement), claimed_until = NULL
    WHERE schedule_id = p_id AND number = p_number;
    IF p_state = 'done' THEN
        UPDATE transfer.schedule SET failures = 0 WHERE id = p_id;
    ELSIF p_state = 'failed' AND p_reason NOT IN ('cancelled', 'paused', 'stopped') THEN
        paused := s.state = 'active'
            AND (p_pause IS NOT NULL OR s.failures + 1 >= p_pause_after);
        UPDATE transfer.schedule SET failures = failures + 1,
            state = CASE WHEN paused THEN 'paused' ELSE state END,
            pause_reason = CASE WHEN paused THEN coalesce(p_pause, 'failures')
                ELSE pause_reason END,
            etag = etag + CASE WHEN paused THEN 1 ELSE 0 END
        WHERE id = p_id;
    END IF;
    RETURN jsonb_build_object('changed', true, 'paused', paused, 'due', r.due_date,
        'amount', coalesce(r.amount, s.amount), 'currency', s.currency);
END;
$$;

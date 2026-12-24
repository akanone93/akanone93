-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Whether a change of the provider with a key may still be running.

-- A first request holds its row from before its work until it ends. The rows written here meet
-- such a row and wait for it; after a short wait the answer is `running`. All rows written here
-- are undone before the function returns. Outcomes: running, clear.
CREATE FUNCTION wallet.probe_request(p_key uuid, p_principal text) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp SET lock_timeout = '50ms' AS $$
BEGIN
    INSERT INTO wallet.kit_requests (key, principal, op, content)
        SELECT p_key, p_principal, o.name, decode(repeat('00', 32), 'hex')
        FROM unnest(ARRAY['wallet.CaptureHold', 'wallet.PlaceHold', 'wallet.Post',
            'wallet.ReleaseHold', 'wallet.Reverse']) AS o(name)
        ON CONFLICT DO NOTHING;
    RAISE EXCEPTION USING ERRCODE = 'WW001';
EXCEPTION
    WHEN SQLSTATE 'WW001' THEN RETURN 'clear';
    WHEN lock_not_available THEN RETURN 'running';
END;
$$;
REVOKE EXECUTE ON FUNCTION wallet.probe_request(uuid, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION wallet.probe_request(uuid, text) TO wallet_write;

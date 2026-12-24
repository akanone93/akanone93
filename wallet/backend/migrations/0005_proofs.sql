-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The sealed proof of a movement, for the watch (proofs §2.2, SAF-019). It is written in the
-- transaction of the cause that rests on it, and it is only ciphertext here: no role of the cell
-- can read it back, change it or remove it.

CREATE TABLE kit.sealed_proofs (
    movement_id uuid PRIMARY KEY,
    sealed bytea NOT NULL CHECK (octet_length(sealed) BETWEEN 29 AND 32768),
    cause_id uuid NOT NULL
);
COMMENT ON TABLE kit.sealed_proofs IS 'Proofs sealed to the proof key of the watch.';
SELECT kit.keep('kit.sealed_proofs', 'history');

-- Only a part that may write movements hands a proof over, so that no other part can take the
-- place of the proof of a movement. A server without that role refuses every part.
CREATE FUNCTION kit.seal_proof(movement uuid, proof bytea) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT pg_has_role(session_user, 'movement_write', 'MEMBER') THEN
        RAISE EXCEPTION 'this part hands over no proof' USING ERRCODE = 'insufficient_privilege';
    END IF;
    INSERT INTO kit.sealed_proofs (movement_id, sealed) VALUES (movement, proof);
END;
$$;

GRANT CREATE ON SCHEMA kit TO wallet_cause;
GRANT INSERT ON kit.sealed_proofs TO wallet_cause;
ALTER FUNCTION kit.seal_proof(uuid, bytea) OWNER TO wallet_cause;
REVOKE CREATE ON SCHEMA kit FROM wallet_cause;
GRANT EXECUTE ON FUNCTION kit.seal_proof(uuid, bytea) TO wallet_part;

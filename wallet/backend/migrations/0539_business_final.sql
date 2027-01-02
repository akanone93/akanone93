-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- A final state is not left again, also by whoever holds the sign-in of the module (BRC-001).

CREATE TRIGGER final_state BEFORE UPDATE OF state ON business.technical_user FOR EACH ROW
    WHEN (OLD.state IN ('revoked') AND NEW.state IS DISTINCT FROM OLD.state)
    EXECUTE FUNCTION kit.refuse_statement();
ALTER TABLE business.technical_user ENABLE ALWAYS TRIGGER final_state;

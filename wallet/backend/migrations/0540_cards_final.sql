-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- A final state is not left again, also by whoever holds the sign-in of the module (BRC-001).

CREATE TRIGGER final_state BEFORE UPDATE OF state ON cards.clearing FOR EACH ROW
    WHEN (OLD.state IN ('booked') AND NEW.state IS DISTINCT FROM OLD.state)
    EXECUTE FUNCTION kit.refuse_statement();
ALTER TABLE cards.clearing ENABLE ALWAYS TRIGGER final_state;

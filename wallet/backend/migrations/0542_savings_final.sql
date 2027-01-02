-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- A final state is not left again, also by whoever holds the sign-in of the module (BRC-001).

CREATE TRIGGER final_state BEFORE UPDATE OF state ON savings.group_line FOR EACH ROW
    WHEN (OLD.state IN ('paid', 'failed') AND NEW.state IS DISTINCT FROM OLD.state)
    EXECUTE FUNCTION kit.refuse_statement();
ALTER TABLE savings.group_line ENABLE ALWAYS TRIGGER final_state;

CREATE TRIGGER final_state BEFORE UPDATE OF state ON savings.premium FOR EACH ROW
    WHEN (OLD.state IN ('paid', 'unpaid') AND NEW.state IS DISTINCT FROM OLD.state)
    EXECUTE FUNCTION kit.refuse_statement();
ALTER TABLE savings.premium ENABLE ALWAYS TRIGGER final_state;

CREATE TRIGGER final_state BEFORE UPDATE OF state ON savings.interest_posting FOR EACH ROW
    WHEN (OLD.state IN ('done', 'refused') AND NEW.state IS DISTINCT FROM OLD.state)
    EXECUTE FUNCTION kit.refuse_statement();
ALTER TABLE savings.interest_posting ENABLE ALWAYS TRIGGER final_state;

CREATE TRIGGER final_state BEFORE UPDATE OF state ON savings.insurer_payment FOR EACH ROW
    WHEN (OLD.state IN ('paid', 'refused') AND NEW.state IS DISTINCT FROM OLD.state)
    EXECUTE FUNCTION kit.refuse_statement();
ALTER TABLE savings.insurer_payment ENABLE ALWAYS TRIGGER final_state;

CREATE TRIGGER final_state BEFORE UPDATE OF state ON savings.rule_run FOR EACH ROW
    WHEN (NEW.state IS DISTINCT FROM OLD.state AND (OLD.state IN ('skipped', 'failed')
        OR (OLD.state = 'done' AND NEW.state <> 'skipped')))
    EXECUTE FUNCTION kit.refuse_statement();
ALTER TABLE savings.rule_run ENABLE ALWAYS TRIGGER final_state;

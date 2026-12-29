-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT r.loan_id, r.anchor::text, r.step
FROM lending.reminder AS r JOIN lending.loan AS l ON l.id = r.loan_id
WHERE NOT r.sent AND l.state IN ('active', 'overdue', 'restructured') AND NOT l.frozen
    AND (l.paused_until IS NULL OR l.paused_until < $1::text::date)
    AND NOT EXISTS (SELECT 1 FROM lending.hardship AS h
        WHERE h.loan_id = r.loan_id AND h.state IN ('requested', 'proposed'))
    AND NOT EXISTS (SELECT 1 FROM lending.reminder AS n WHERE n.loan_id = r.loan_id
        AND (n.anchor, n.step) > (r.anchor, r.step))
ORDER BY r.loan_id, r.anchor, r.step LIMIT $2

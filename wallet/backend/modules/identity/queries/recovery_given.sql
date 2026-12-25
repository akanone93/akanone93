-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT p.kind, p.at FROM identity.recovery AS r
JOIN identity.session_proof AS p ON p.session_id = r.session_id AND p.passed
WHERE r.id = $1
UNION ALL
SELECT c.kind, c.at FROM identity.recovery_confirmation AS c WHERE c.recovery_id = $1
LIMIT 20

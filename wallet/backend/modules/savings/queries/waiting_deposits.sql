-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(d)::text FROM savings.deposit AS d
WHERE d.state IN ('opening', 'closing', 'matured') OR (d.state = 'open' AND d.certificate_ref IS NULL)
ORDER BY d.id
LIMIT 500

-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT DISTINCT ON (kind) approval_id, content, request, device_id, session_id
FROM trust.proof_given WHERE party_id = $1
ORDER BY kind, id DESC
LIMIT 2

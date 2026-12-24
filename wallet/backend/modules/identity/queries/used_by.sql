-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT operation, action_key::text, methods, level, evidence_hash
FROM identity.evidence WHERE approval_id = $1
LIMIT 1

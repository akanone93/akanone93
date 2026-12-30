-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT device_id, sealed FROM identity.approval_proof
WHERE approval_id = $1 ORDER BY device_id LIMIT 10

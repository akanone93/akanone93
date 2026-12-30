-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Only a trusted phone takes access away without a session (TRS-013).
SELECT k.party_id FROM identity.device_key AS k
JOIN identity.device AS d ON d.id = k.device_id
WHERE k.thumbprint = $1 AND k.kind = 'phone' AND k.ended_at IS NULL
    AND k.guard_state = 'entered' AND d.state IN ('trusted', 'limited')
LIMIT 1

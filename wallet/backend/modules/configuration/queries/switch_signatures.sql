-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.name, s.signer, s.key_id, s.signature, to_char(s.signed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
FROM config.feature_state f
JOIN config.switch_signature s ON s.name = f.name AND s.number = f.number
ORDER BY s.name, s.signer
LIMIT 30000

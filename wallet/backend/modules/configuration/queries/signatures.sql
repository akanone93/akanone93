-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.release_id, a.signer, a.key_id, a.signature, to_char(a.signed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
FROM config.approval a JOIN config.release r ON r.id = a.release_id AND r.change_id = a.change_id
WHERE r.id = ANY ($1)
ORDER BY a.release_id, a.signer
LIMIT 10000

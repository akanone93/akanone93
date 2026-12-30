-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.state = 'given' AND (r.expires_at IS NULL OR r.expires_at > clock_timestamp())
FROM consent.record AS r WHERE r.id = $1
LIMIT 1

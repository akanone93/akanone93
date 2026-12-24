-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.closed_at IS NOT NULL FROM consent.deletion AS d WHERE d.request_id = $1::text::uuid
LIMIT 1

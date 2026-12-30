-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT consent.hold_json(h), h.reason, h.state FROM consent.hold AS h WHERE h.id = $1::text::uuid
LIMIT 1

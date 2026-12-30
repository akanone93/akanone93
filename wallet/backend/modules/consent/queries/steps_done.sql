-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.step, s.module FROM consent.erase_step AS s
WHERE s.request_id = $1::text::uuid AND s.state = 'done' ORDER BY s.step, s.module LIMIT 1000

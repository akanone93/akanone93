-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.state, p.ref_hash FROM consent.part AS p
WHERE p.request_id = $1::text::uuid AND p.module = $2
LIMIT 1

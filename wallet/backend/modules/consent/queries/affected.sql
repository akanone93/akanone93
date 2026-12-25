-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.parties FROM consent.affected AS a WHERE a.incident_id = $1::text::uuid
LIMIT 1

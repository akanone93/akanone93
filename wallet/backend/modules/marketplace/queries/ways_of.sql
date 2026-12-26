-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.contact_ref, p.complaint_channel_ref FROM market.partner AS p WHERE p.id = $1
LIMIT 1

-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.id, p.state, p.version,
    coalesce(p.last_signed_in_at, p.changed_at) < transaction_timestamp() - interval '45 days'
FROM staff.person AS p WHERE p.id = ANY($1) ORDER BY p.id FOR UPDATE

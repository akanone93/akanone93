-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id::text, r.file_ref FROM consent.request AS r
WHERE r.file_expires_at <= clock_timestamp() AND NOT r.file_deleted ORDER BY r.file_expires_at LIMIT $1

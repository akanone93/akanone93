-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE migration.line AS l SET sealed = NULL FROM migration.run AS r
WHERE r.id = l.run_id AND r.ended_at < transaction_timestamp() - make_interval(days => $1) AND l.sealed IS NOT NULL

-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE migration.file AS f SET deleted_at = transaction_timestamp() FROM migration.run AS r
WHERE r.id = f.run_id AND r.ended_at < transaction_timestamp() - make_interval(days => $1) AND f.deleted_at IS NULL

-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE consent.request SET file_deleted = true WHERE id = $1::text::uuid

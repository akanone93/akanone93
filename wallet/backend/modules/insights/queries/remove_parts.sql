-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
DELETE FROM insight.part WHERE party_id = $1 AND entry_id = $2::text::uuid

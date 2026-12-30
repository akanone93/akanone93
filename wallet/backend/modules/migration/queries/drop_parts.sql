-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE migration.part SET sealed = NULL WHERE run_id = $1 AND object_type = $2 AND upload = $3

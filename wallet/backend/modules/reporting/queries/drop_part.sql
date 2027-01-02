-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.part SET removed = true WHERE run_id = $1 AND attempt = $2 AND position = $3

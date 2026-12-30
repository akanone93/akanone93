-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT coalesce((SELECT f.up_to FROM risk.feed AS f), to_timestamp(946684800)), transaction_timestamp() LIMIT 1

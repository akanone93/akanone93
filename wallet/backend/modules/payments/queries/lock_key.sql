-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT k.key FROM payment.request_key k WHERE k.key = ANY ($1) ORDER BY k.key FOR UPDATE

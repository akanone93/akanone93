-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.product SET state = 'withdrawn' WHERE state = 'offered' AND version < $1

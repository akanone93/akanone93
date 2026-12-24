-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- The end of a hold by time (CRD-046).

ALTER TABLE cards.authorisation ADD COLUMN hold_expires_ms bigint;
CREATE INDEX authorisation_expiry ON cards.authorisation (hold_expires_ms, id)
    WHERE state = 'held';

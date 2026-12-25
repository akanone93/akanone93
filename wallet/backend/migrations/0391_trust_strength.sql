-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A lift by the own phone, the undo included, is confirmed with `approve+` (ADR W-0022):
-- a thief with the unlocked phone must not undo a stop.
ALTER TABLE trust.protection ADD CONSTRAINT own_lift_is_strong CHECK (
    lift_way IS NULL OR lift_way = 'branch' OR lift_strength IS NOT DISTINCT FROM 'approve_plus');

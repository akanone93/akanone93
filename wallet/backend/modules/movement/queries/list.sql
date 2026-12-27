SELECT id FROM (
    (SELECT m.id, m.created_ms FROM movement.movement AS m
    WHERE m.party = $1
      AND (m.created_ms, m.id) < ($2, $3)
      AND ($5::text IS NULL OR m.movement_type = $5)
      AND ($6::text IS NULL OR m.state = $6)
      AND ($7::text IS NULL OR m.currency = $7)
      AND ($8::bigint IS NULL OR m.amount >= $8)
      AND ($9::bigint IS NULL OR m.amount <= $9)
      AND ($10::bigint IS NULL OR m.created_ms >= $10)
      AND ($11::bigint IS NULL OR m.created_ms <= $11)
      AND ($12::uuid IS NULL OR m.quote_id = $12)
      AND ($13::uuid IS NULL OR m.source = $13 OR m.destination = $13)
      AND ($14::text IS NULL OR m.quote_id IN (
          SELECT r.quote_id FROM movement.quote_reference AS r WHERE r.reference = $14
          UNION ALL SELECT d.quote_id FROM movement.quote_debit AS d WHERE d.reference = $14))
      AND ($15::text IS NULL OR m.id IN (
          SELECT v.movement_id FROM movement.verdict AS v
          WHERE v.network_ref IS NOT NULL AND lower(v.network_ref) = lower($15)
          UNION ALL SELECT i.movement_id FROM movement.incoming AS i
          WHERE lower(i.network_ref) = lower($15)))
    ORDER BY m.created_ms DESC, m.id DESC LIMIT $4)
    UNION ALL
    (SELECT m.id, m.created_ms FROM movement.movement AS m
    WHERE m.destination_party = $1 AND m.party <> $1 AND m.state = 'completed'
      -- The quote is the payer's alone.
      AND $12::uuid IS NULL
      AND (m.created_ms, m.id) < ($2, $3)
      AND ($5::text IS NULL OR m.movement_type = $5)
      AND ($6::text IS NULL OR m.state = $6)
      AND ($7::text IS NULL OR m.currency = $7)
      AND ($8::bigint IS NULL OR m.amount >= $8)
      AND ($9::bigint IS NULL OR m.amount <= $9)
      AND ($10::bigint IS NULL OR m.created_ms >= $10)
      AND ($11::bigint IS NULL OR m.created_ms <= $11)
      AND ($12::uuid IS NULL OR m.quote_id = $12)
      AND ($13::uuid IS NULL OR m.source = $13 OR m.destination = $13)
      AND ($14::text IS NULL OR m.quote_id IN (
          SELECT r.quote_id FROM movement.quote_reference AS r WHERE r.reference = $14
          UNION ALL SELECT d.quote_id FROM movement.quote_debit AS d WHERE d.reference = $14))
      AND ($15::text IS NULL OR m.id IN (
          SELECT v.movement_id FROM movement.verdict AS v
          WHERE v.network_ref IS NOT NULL AND lower(v.network_ref) = lower($15)
          UNION ALL SELECT i.movement_id FROM movement.incoming AS i
          WHERE lower(i.network_ref) = lower($15)))
    ORDER BY m.created_ms DESC, m.id DESC LIMIT $4)
) AS found ORDER BY created_ms DESC, id DESC LIMIT $4

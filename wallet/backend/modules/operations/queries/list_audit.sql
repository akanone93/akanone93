SELECT a.id, (extract(epoch FROM a.at) * 1000)::bigint, a.actor_id, a.action, a.subject_ids, a.reason_code, a.result
FROM operations.audit AS a
WHERE a.restriction = ANY($1) AND a.party_id = $2
  AND ($3::text IS NULL OR a.actor_id = $3)
  AND ($4::text IS NULL OR a.subject_ids @> ARRAY[$4::text])
  AND ($5::text IS NULL OR a.role = $5)
  AND ($6::text IS NULL OR a.action = $6)
  AND ($7::text IS NULL OR a.result = $7)
  AND ($8::text IS NULL OR a.reason_code = $8)
  AND ($9::bigint IS NULL OR a.at >= to_timestamp($9::bigint / 1000.0))
  AND ($10::bigint IS NULL OR a.at < to_timestamp($10::bigint / 1000.0))
  AND ($11::bigint IS NULL OR a.seq < $11)
ORDER BY a.seq DESC
LIMIT 101

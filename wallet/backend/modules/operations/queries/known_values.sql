SELECT v.name, (extract(epoch FROM v.seen_at) * 1000)::bigint
FROM operations.system_value AS v WHERE v.area = $1
ORDER BY v.name
LIMIT 1000

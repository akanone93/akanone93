SELECT n.id, n.team, n.shift, n.note, n.author, n.acknowledged_by
FROM operations.shift_note AS n WHERE n.team = $1
ORDER BY n.written_at DESC
LIMIT 50

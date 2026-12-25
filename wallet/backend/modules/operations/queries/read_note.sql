SELECT n.team, n.shift, n.note, n.author, n.acknowledged_by FROM operations.shift_note AS n WHERE n.id = $1 LIMIT 1

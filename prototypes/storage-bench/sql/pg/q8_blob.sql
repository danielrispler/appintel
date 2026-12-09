SELECT b.bytes FROM evidence ev JOIN blob b ON b.id = ev.blob_id WHERE ev.id = $1

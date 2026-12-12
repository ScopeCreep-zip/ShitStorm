PRAGMA foreign_keys=ON;
CREATE TABLE receipt (id TEXT PRIMARY KEY, source_id TEXT NOT NULL, received_at TEXT NOT NULL, status INTEGER NOT NULL CHECK(status BETWEEN 100 AND 599), digest TEXT CHECK(digest IS NULL OR length(digest)=64), parser_version TEXT NOT NULL, bytes INTEGER NOT NULL CHECK(bytes>=0));
CREATE TABLE cursor (source_id TEXT PRIMARY KEY, cursor_json TEXT NOT NULL CHECK(json_valid(cursor_json)), etag TEXT, last_modified TEXT, last_success TEXT);
CREATE TABLE pending_batch (batch_id TEXT PRIMARY KEY, source_id TEXT NOT NULL, receipt_id TEXT NOT NULL REFERENCES receipt(id), expected_chunks INTEGER NOT NULL CHECK(expected_chunks>0), status TEXT NOT NULL CHECK(status IN ('staged','sent','acked','rejected')));
PRAGMA user_version=1;

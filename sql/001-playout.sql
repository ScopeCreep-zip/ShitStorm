PRAGMA foreign_keys=ON;
CREATE TABLE aired (epoch TEXT NOT NULL, start_frame INTEGER NOT NULL CHECK(start_frame>=0), end_frame INTEGER NOT NULL CHECK(end_frame>start_frame), product_id TEXT NOT NULL, publication_id TEXT, revision INTEGER, snapshot_digest TEXT, result TEXT NOT NULL CHECK(result IN ('aired','partial','fallback','not_sent')), started_at TEXT NOT NULL, PRIMARY KEY(epoch,start_frame));
CREATE TABLE rotation (entity_id TEXT NOT NULL, product_id TEXT NOT NULL, aired_at TEXT NOT NULL, PRIMARY KEY(entity_id,product_id));
CREATE TABLE speech_cache (cache_key TEXT PRIMARY KEY, frames INTEGER NOT NULL CHECK(frames>=0), bytes INTEGER NOT NULL CHECK(bytes>=0), publication_id TEXT, revision INTEGER, last_used TEXT NOT NULL);
PRAGMA user_version=1;

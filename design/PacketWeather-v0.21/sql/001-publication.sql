PRAGMA foreign_keys=ON;
CREATE TABLE publication (id TEXT NOT NULL, revision INTEGER NOT NULL CHECK(revision>0), created_at TEXT NOT NULL, expires_at TEXT, body TEXT NOT NULL CHECK(json_valid(body)), digest TEXT NOT NULL CHECK(length(digest)=64), PRIMARY KEY(id,revision));
CREATE TABLE invalidation (id TEXT NOT NULL, revision INTEGER NOT NULL, at TEXT NOT NULL, reason TEXT NOT NULL, PRIMARY KEY(id,revision), FOREIGN KEY(id,revision) REFERENCES publication(id,revision));
CREATE TABLE export_outbox (id TEXT NOT NULL, revision INTEGER NOT NULL, body TEXT NOT NULL CHECK(json_valid(body)), acked_at TEXT, PRIMARY KEY(id,revision), FOREIGN KEY(id,revision) REFERENCES publication(id,revision));
CREATE TRIGGER immutable_publication_update BEFORE UPDATE ON publication BEGIN SELECT RAISE(ABORT,'immutable publication'); END;
PRAGMA user_version=1;

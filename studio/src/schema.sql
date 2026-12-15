PRAGMA journal_mode=WAL;
PRAGMA synchronous=FULL;
PRAGMA foreign_keys=ON;
CREATE TABLE IF NOT EXISTS actors(
 scope TEXT NOT NULL, id TEXT NOT NULL, kind TEXT NOT NULL, epoch INTEGER NOT NULL DEFAULT 1,
 graph INTEGER NOT NULL DEFAULT 1, rev INTEGER NOT NULL DEFAULT 0, initial TEXT NOT NULL, state TEXT NOT NULL,
 PRIMARY KEY(scope,id));
CREATE TABLE IF NOT EXISTS control(
 scope TEXT PRIMARY KEY, paused INTEGER NOT NULL DEFAULT 0, breakpoint TEXT,
 clock INTEGER NOT NULL DEFAULT 0, seed INTEGER NOT NULL DEFAULT 42);
CREATE TABLE IF NOT EXISTS work(
 seq INTEGER PRIMARY KEY, scope TEXT NOT NULL, op TEXT NOT NULL, target TEXT NOT NULL, digest TEXT NOT NULL,
 input TEXT NOT NULL, bytes INTEGER NOT NULL, lane INTEGER NOT NULL, phase INTEGER NOT NULL, accepted_at INTEGER NOT NULL,
 outcome TEXT, result_rev INTEGER, state_hash TEXT, admitted_ms INTEGER NOT NULL DEFAULT 0,
 UNIQUE(scope,op), FOREIGN KEY(scope,target) REFERENCES actors(scope,id));
CREATE INDEX IF NOT EXISTS ready ON work(scope,lane,seq) WHERE phase<4;
CREATE INDEX IF NOT EXISTS quota ON work(scope,target) WHERE phase<4;
CREATE INDEX IF NOT EXISTS terminal_faults ON work(scope,target,seq)
 WHERE phase=4 AND outcome IN ('PoisonedInput','HandlerFault','PolicyFault','Expired','ClockInvalid');
CREATE TABLE IF NOT EXISTS trace(
 cursor INTEGER PRIMARY KEY, scope TEXT NOT NULL, op TEXT NOT NULL, target TEXT NOT NULL, action TEXT NOT NULL,
 step TEXT NOT NULL, rev INTEGER NOT NULL, clock INTEGER NOT NULL, result TEXT);
CREATE INDEX IF NOT EXISTS cursor_scope ON trace(scope,cursor);
CREATE INDEX IF NOT EXISTS by_op ON trace(scope,op);
-- One bounded draft predecessor per actor. Journal replay derives it from
-- events and does not depend on this replaceable live projection.
CREATE TABLE IF NOT EXISTS draft_base(
 scope TEXT NOT NULL, target TEXT NOT NULL, op TEXT NOT NULL, rev INTEGER NOT NULL, prior TEXT NOT NULL,
 PRIMARY KEY(scope,target), FOREIGN KEY(scope,op) REFERENCES work(scope,op));
CREATE TABLE IF NOT EXISTS events(
 cursor INTEGER PRIMARY KEY REFERENCES trace(cursor), scope TEXT NOT NULL, op TEXT NOT NULL,
 target TEXT NOT NULL, rev INTEGER NOT NULL, digest TEXT NOT NULL, UNIQUE(scope,target,rev));
CREATE TABLE IF NOT EXISTS intents(
 scope TEXT NOT NULL, op TEXT NOT NULL, target TEXT NOT NULL, rev INTEGER NOT NULL, message TEXT NOT NULL,
 PRIMARY KEY(scope,op));
CREATE TABLE IF NOT EXISTS audit(
 seq INTEGER PRIMARY KEY, scope TEXT NOT NULL, code TEXT NOT NULL, op TEXT NOT NULL, policy INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS waits(
 scope TEXT NOT NULL, op TEXT NOT NULL, dependency TEXT NOT NULL, deadline INTEGER NOT NULL,
 PRIMARY KEY(scope,op), FOREIGN KEY(scope,op) REFERENCES work(scope,op));
CREATE TABLE IF NOT EXISTS assertions(
 seq INTEGER PRIMARY KEY, scope TEXT NOT NULL, op TEXT NOT NULL, target TEXT NOT NULL,
 digest TEXT NOT NULL, record TEXT NOT NULL, UNIQUE(scope,op),
 FOREIGN KEY(scope,target) REFERENCES actors(scope,id));
CREATE INDEX IF NOT EXISTS recent_assertion ON assertions(scope,target,seq);
-- The journal is retained. Each actor has at most one recovery snapshot.
CREATE INDEX IF NOT EXISTS actor_history ON events(scope,target,cursor);
CREATE TABLE IF NOT EXISTS actor_snapshots(
 scope TEXT NOT NULL, target TEXT NOT NULL, rev INTEGER NOT NULL CHECK(rev>0),
 cursor INTEGER NOT NULL REFERENCES events(cursor), body TEXT NOT NULL, checksum TEXT NOT NULL,
 PRIMARY KEY(scope,target), FOREIGN KEY(scope,target) REFERENCES actors(scope,id));
CREATE TABLE IF NOT EXISTS snapshot_dirty(
 scope TEXT NOT NULL, target TEXT NOT NULL, since_ms INTEGER NOT NULL,
 PRIMARY KEY(scope,target), FOREIGN KEY(scope,target) REFERENCES actors(scope,id));
CREATE INDEX IF NOT EXISTS snapshot_oldest ON snapshot_dirty(since_ms);
-- One fixed, local recipient. Existing admissions keep the previous routing contract.
CREATE TABLE IF NOT EXISTS feed_binding(
 id INTEGER PRIMARY KEY CHECK(id=1), recipient TEXT NOT NULL, after_seq INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS feed_outbox(
 scope TEXT NOT NULL, target TEXT NOT NULL, op TEXT NOT NULL,
 ordinal INTEGER NOT NULL CHECK(ordinal>0), cursor INTEGER NOT NULL UNIQUE REFERENCES events(cursor),
 body TEXT NOT NULL, digest TEXT NOT NULL,
 state TEXT NOT NULL DEFAULT 'queued' CHECK(state IN ('queued','unknown','confirmed')),
 receipt TEXT, stamp TEXT, attempts INTEGER NOT NULL DEFAULT 0,
 CHECK((state='confirmed')=(receipt IS NOT NULL)),
 CHECK((state='confirmed')=(stamp IS NOT NULL)),
 PRIMARY KEY(scope,op), UNIQUE(scope,target,ordinal),
 FOREIGN KEY(scope,op) REFERENCES intents(scope,op));
CREATE INDEX IF NOT EXISTS feed_pending ON feed_outbox(scope,target,ordinal) WHERE state!='confirmed';
-- No effect call has been made at a recorded preflight failure.
CREATE TABLE IF NOT EXISTS feed_delay(
 scope TEXT NOT NULL, op TEXT NOT NULL, seq INTEGER NOT NULL CHECK(seq BETWEEN 1 AND 6),
 observed INTEGER NOT NULL, due INTEGER, reason TEXT NOT NULL
 CHECK(reason IN ('Busy','Expired','ClockInvalid','Exhausted')),
 CHECK((reason='Busy')=(due IS NOT NULL)),
 CHECK(due IS NULL OR (seq<=5 AND due>observed)),
 PRIMARY KEY(scope,op,seq), FOREIGN KEY(scope,op) REFERENCES feed_outbox(scope,op));

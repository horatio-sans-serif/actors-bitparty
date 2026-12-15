//! The journal owns admission. A slot belongs to an unfinished command OR
//! its undelivered notice. Both states are read in the admission transaction.
use super::{Lane, Result, feed::Binding};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

// A new paired command can produce one field-name-only notification. If its
// detail exceeds the reservation, the recipient must refresh the whole actor.
pub(super) const NOTICE_ALLOWANCE: i64 = 1024;
const MIB: i64 = 1024 * 1024;

fn limits(lane: Lane) -> (i64, i64) {
    match lane {
        Lane::Emergency => (1024, 16 * MIB),
        Lane::Stage => (1016, 16 * MIB - 65536),
        Lane::Interactive | Lane::Background => (1000, 15 * MIB),
    }
}

pub(super) struct Usage {
    pub(super) pending: i64,
    unconfirmed: i64,
    reserved: i64,
    allowance: i64,
}

impl Usage {
    pub(super) fn read(
        db: &Connection,
        binding: Option<&Binding>,
        scope: &str,
        target: &str,
    ) -> Result<Self> {
        let (cutoff, allowance) =
            binding.map_or((i64::MAX, 0), |b| (b.after_seq, NOTICE_ALLOWANCE));
        // Measure UTF-8 bytes. The stored size is also checked against the
        // canonical envelope before dispatch, but is not trusted for admission.
        let (pending, reserved): (i64, i64) = db
            .prepare_cached(
                "SELECT count(*),coalesce(sum(octet_length(input) +
                   CASE WHEN seq>?3 THEN ?4 ELSE 0 END),0)
                 FROM work WHERE scope=?1 AND target=?2 AND phase<4",
            )?
            .query_row(params![scope, target, cutoff, allowance], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
        let (unconfirmed, bytes): (i64, i64) = if binding.is_some() {
            db.prepare_cached(
                "SELECT count(*),coalesce(sum(octet_length(body)),0)
                 FROM feed_outbox WHERE scope=? AND target=? AND state!='confirmed'",
            )?
            .query_row([scope, target], |r| Ok((r.get(0)?, r.get(1)?)))?
        } else {
            (0, 0)
        };
        Ok(Self {
            pending,
            unconfirmed,
            reserved: reserved + bytes,
            allowance,
        })
    }
    pub(super) fn full(&self, lane: Lane, new_bytes: i64) -> bool {
        let (messages, bytes) = limits(lane);
        self.pending + self.unconfirmed >= messages
            || self.reserved + self.allowance + new_bytes > bytes
    }
    pub(super) fn view(&self) -> Value {
        let (messages, bytes) = limits(Lane::Interactive);
        json!({"unconfirmed":self.unconfirmed,"reservedBytes":self.reserved,
            "ordinaryMessages":messages,"ordinaryBytes":bytes,
            "ordinaryFull":self.full(Lane::Interactive,1)})
    }
}

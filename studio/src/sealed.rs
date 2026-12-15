//! One encrypted record per role and occurrence in the loaded publication.
//! Trust comes only from the operator's public grant file. The worker has no
//! recipient decryption key. Replay needs neither the grant nor a live clock.
use crate::{Command, Host, Lane, Result, SigningKey, actor::Previous, host, signed};
use ed25519_dalek::{Signature, VerifyingKey};
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

const NATIVE: &str = "brunch.sealed/2";
pub const WINDOW: i64 = 4 * 60 * 60 * 1000;

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn exact(s: &str, n: usize) -> bool {
    s.len() == 2 * n
        && s.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}
fn decode<const N: usize>(s: &str) -> Option<[u8; N]> {
    if !exact(s, N) {
        return None;
    }
    let mut bytes = [0; N];
    for (i, v) in bytes.iter_mut().enumerate() {
        *v = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(bytes)
}
fn verify(pubkey: &str, body: Value, signature: &str) -> bool {
    let (Some(key), Some(sig)) = (decode(pubkey), decode(signature)) else {
        return false;
    };
    VerifyingKey::from_bytes(&key).is_ok_and(|k| {
        k.verify_strict(body.to_string().as_bytes(), &Signature::from_bytes(&sig))
            .is_ok()
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Grant {
    schema: String,
    publisher: String,
    manifest: String,
    issued: i64,
    owner: String,
    players: Vec<Vec<String>>,
}

pub struct Grants {
    grant: Grant,
    public: Value,
    pin: String,
}
impl Grants {
    pub fn new(key: &SigningKey, public: Value) -> Result<Self> {
        let g: Grant =
            serde_json::from_value(public.clone()).map_err(|_| "invalid performer grants")?;
        let valid = |s: &str| {
            decode(s).is_some_and(|b| VerifyingKey::from_bytes(&b).is_ok_and(|k| !k.is_weak()))
        };
        let version = if g.players.iter().any(|p| p.len() == 4) {
            "brunch.grants/2"
        } else {
            "brunch.grants/1"
        };
        if g.schema != version
            || hex(&key.verifying_key().to_bytes()) != g.publisher
            || !exact(&g.manifest, 32)
            || g.issued <= 0
            || g.issued > 9_007_199_254_740_991 - WINDOW
            || !(1..=2).contains(&g.players.len())
            || !valid(&g.owner)
            || g.publisher == g.owner
        {
            return Err("invalid performer grant".into());
        }
        for (i, player) in g.players.iter().enumerate() {
            let [role, id, encryption, rest @ ..] = player.as_slice() else {
                return Err("incomplete player grant".into());
            };
            if !rest.is_empty() && !matches!(rest,[format] if format==NATIVE) {
                return Err("invalid player format".into());
            }
            if !matches!(role.as_str(), "Guitar" | "Vocal")
                || id == &g.owner
                || id == &g.publisher
                || !valid(id)
                || !exact(encryption, 422)
                || g.players[..i]
                    .iter()
                    .any(|prev| role == &prev[0] || id == &prev[1] || encryption == &prev[2])
            {
                return Err("invalid or repeated player identity".into());
            }
        }
        Ok(Self {
            grant: g,
            pin: host::hash(&public),
            public,
        })
    }
    fn current(&self, db: &Connection, now: i64, slot: Option<&str>) -> Result<bool> {
        let g = &self.grant;
        if !(g.issued..g.issued + WINDOW).contains(&now) {
            return Ok(false);
        }
        let raw: String = db.query_row(
            "SELECT state FROM actors WHERE scope='brunch' AND id='set'",
            [],
            |r| r.get(0),
        )?;
        let loaded = serde_json::from_str::<Value>(&raw)?["published"].take();
        Ok(loaded["manifest"] == g.manifest
            && slot.is_none_or(|id| {
                loaded["body"]["rows"]
                    .as_array()
                    .is_some_and(|rows| rows.iter().any(|row| row["id"] == id))
            }))
    }
}
#[cfg(test)]
pub fn configure(h: &mut Host, key: &SigningKey, g: Value) -> Result<()> {
    h.grants = Some(Grants::new(key, g)?);
    Ok(())
}

pub fn message(c: &Command) -> Value {
    let p = &c.payload;
    json!([
        p.get("format")
            .and_then(Value::as_str)
            .unwrap_or("brunch.sealed/1"),
        p["grant"],
        p["role"],
        p["slot"],
        c.operation_id,
        c.expected_revision,
        p["cipher"]
    ])
}
fn shape(c: &Command) -> bool {
    let p = &c.payload;
    c.scope_id == "brunch"
        && c.target_actor_id == "mail"
        && c.action == "SealNote"
        && c.schema_version == 1
        && c.authority_epoch == 1
        && c.graph_revision == 1
        && c.exchange_id == "brunch.exchange"
        && !c.operation_id.is_nil()
        && c.expected_revision >= 0
        && p.as_object().is_some_and(|o| match o.get("format") {
            None => o.len() == 5,
            Some(tag) => o.len() == 6 && tag == NATIVE,
        })
        && p["grant"].as_str().is_some_and(|s| exact(s, 32))
        && matches!(p["role"].as_str(), Some("Vocal" | "Guitar"))
        && p["slot"].as_str().is_some_and(|s| {
            (1..=96).contains(&s.len())
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
        })
        && p["cipher"].as_str().is_some_and(|s| exact(s, 384))
        && p["signature"].as_str().is_some_and(|s| exact(s, 64))
}
pub fn permits(grants: Option<&Grants>, db: &Connection, c: &Command, now: i64) -> Result<bool> {
    let Some(auth) = grants else { return Ok(false) };
    let p = &c.payload;
    Ok(shape(c)
        && p["grant"] == auth.pin
        && auth.grant.players.iter().any(|player| {
            p["role"] == player[0] && player.get(3).map(String::as_str) == p["format"].as_str()
        })
        && verify(
            &auth.grant.owner,
            message(c),
            p["signature"].as_str().unwrap(),
        )
        && auth.current(db, now, p["slot"].as_str())?)
}

pub fn reduce(
    state: &Value,
    c: &Command,
    _: Option<&Previous>,
) -> std::result::Result<Value, &'static str> {
    if !shape(c) {
        return Err("BadSchema");
    }
    let p = &c.payload;
    let mut letters = if state["grant"] == p["grant"] {
        state["letters"].as_array().ok_or("BadSchema")?.clone()
    } else {
        vec![]
    };
    letters.retain(|v| v["packet"]["role"] != p["role"] || v["packet"]["slot"] != p["slot"]);
    if letters.len() >= 128 {
        return Err("QueueFull");
    }
    letters.push(json!({"id":c.operation_id,"expected":c.expected_revision,"packet":p}));
    Ok(json!({"grant":p["grant"],"letters":letters}))
}

pub fn route(h: &mut Host, key: &SigningKey, request: &Value) -> Result<Value> {
    let deny = |h: &Host| h.deny("brunch", "PermissionDenied");
    let Some(auth) = &h.grants else {
        return deny(h);
    };
    let payload = &request["command"];
    let verb = request["op"].as_str();
    if verb == Some("send") {
        let Ok(c) = serde_json::from_value::<Command>(payload.clone()) else {
            return deny(h);
        };
        if c.target_actor_id != "mail"
            || c.scope_id != "brunch"
            || serde_json::to_value(&c)? != *payload
        {
            return deny(h);
        }
        let mut r = h.submit("brunch", &c, Lane::Interactive)?;
        if r["status"] == "accepted" {
            h.drain("brunch")?;
            r = h.get_receipt("brunch", &c.operation_id.to_string())?;
        }
        if !r["error"].is_null() {
            return Ok(r);
        }
        let body = json!({"schema":"brunch.sealedReceipt/1","receipt":r});
        return Ok(signed(
            key,
            &json!({"body":body,"manifest":host::hash(&body)}),
        ));
    }
    let rev: i64 = h.db.query_row(
        "SELECT rev FROM actors WHERE scope='brunch' AND id='mail'",
        [],
        |r| r.get(0),
    )?;
    let body = match verb {
        Some("noteGrant") if auth.current(&h.db, h.clock.now()?, None)? => {
            json!({"schema":"brunch.catalog/1","grant":auth.public,"pin":auth.pin,"revision":rev})
        }
        Some("inbox") => {
            let m = &payload["message"];
            let Some(player) = auth.grant.players.iter().find(|p| m[2] == p[0]) else {
                return deny(h);
            };
            if m.as_array().is_none_or(|a| a.len() != 6)
                || m[5] != rev
                || m[0] != "brunch.read/1"
                || m[1] != auth.pin
                || !m[3].is_string()
                || !m[4].as_str().is_some_and(|n| {
                    Uuid::parse_str(n).is_ok_and(|id| !id.is_nil() && id.to_string() == n)
                })
                || !verify(
                    &player[1],
                    m.clone(),
                    payload["signature"].as_str().unwrap_or(""),
                )
                || !auth.current(&h.db, h.clock.now()?, m[3].as_str())?
            {
                return deny(h);
            }
            let state = h.projection("brunch", "mail")?;
            let letter = state["letters"].as_array().and_then(|a| {
                a.iter().find(|item| {
                    let p = &item["packet"];
                    p["grant"] == auth.pin && p["role"] == m[2] && p["slot"] == m[3]
                })
            });
            json!({"schema":"brunch.inbox/1","message":m,"letter":letter,"revision":rev})
        }
        _ => return deny(h),
    };
    Ok(signed(
        key,
        &json!({"body":body,"manifest":host::hash(&body)}),
    ))
}

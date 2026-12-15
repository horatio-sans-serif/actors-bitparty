//! Local JSON line adapter. Ingress grants come from the host, never from a command.
mod actor;
mod band;
mod debug;
mod host;
mod logic;
#[cfg(test)]
mod tests;
mod thermostat;
use actor::Command;
use ed25519_dalek::{Signer, SigningKey};
use host::{Host, Lane, Result};
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Write},
    path::Path,
};
use uuid::Uuid;

fn fixtures(path: &Path) -> Result<Host> {
    let mut h = Host::open(path)?;
    h.install(
        "brunch",
        "set",
        "bandplan.set/1",
        band::initial(),
        band::reduce,
    )?;
    h.install(
        "home",
        "room",
        "thermostat/1",
        thermostat::initial(),
        thermostat::reduce,
    )?;
    for scope in ["brunch", "home"] {
        h.install(scope, "logic", "handler/1", logic::initial(), logic::reduce)?;
    }
    // Validate every loaded actor before resuming any queued operations.
    h.snapshot_wait()?;
    for scope in ["brunch", "home"] {
        h.drain(scope)?;
    }
    Ok(h)
}
fn signing_key(dir: &Path) -> Result<SigningKey> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let path = dir.join("fixture-signing.key");
    if !path.exists() {
        let mut bytes = [0; 32];
        std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        let mut f = std::fs::OpenOptions::new()
            .mode(0o600)
            .write(true)
            .create_new(true)
            .open(&path)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
    }
    let seed: [u8; 32] = std::fs::read(&path)?
        .try_into()
        .map_err(|_| "bad fixture key")?;
    Ok(SigningKey::from_bytes(&seed))
}
fn signed(key: &SigningKey, published: &Value) -> Value {
    let body = published["body"].to_string();
    let signature = key.sign(body.as_bytes()).to_bytes();
    json!({"body":body,"manifest":published["manifest"],"signature":signature.as_slice(),"publicKey":key.verifying_key().to_bytes()})
}

fn respond(h: &mut Host, key: &SigningKey, request: Value) -> Result<Value> {
    let (scope, target) = match request["scope"].as_str() {
        Some("brunch") => ("brunch", "set"),
        Some("home") => ("home", "room"),
        _ => return Ok(json!({"error":"PermissionDenied"})),
    };
    let target = match request.get("target") {
        None => target,
        Some(v) if v == target => target,
        Some(v) if v == "logic" => "logic",
        _ => return h.deny(scope, "NoRoute"),
    };
    let cmd = &request["command"];
    match request["op"].as_str() {
        Some("state") => {
            let mut v = h.view(scope, target, request["cursor"].as_i64().unwrap_or(0))?;
            v["diagnostics"] = h.diagnostics(scope)?;
            v["assertion"] = h.latest_check(scope, target)?;
            Ok(v)
        }
        Some("receipt") => h.get_receipt(scope, request["id"].as_str().unwrap_or("")),
        Some("compare") => h.compare(
            scope,
            target,
            request["cursor"].as_i64().unwrap_or(0),
            request["pin"].as_str().unwrap_or(""),
        ),
        Some("replay") => h.replay(
            scope,
            target,
            request["cursor"].as_i64().unwrap_or(i64::MAX),
        ),
        Some("key") => Ok(json!(key.verifying_key().to_bytes())),
        // Only sign the committed active row. No caller-supplied fields enter this receipt.
        Some("activation" | "stage") if scope == "brunch" && target == "set" => {
            let state = h.projection(scope, target)?;
            let active = &state["active"];
            let published = &state["published"];
            if published.is_null() {
                return Ok(Value::Null);
            }
            let matches = !active.is_null()
                && active["manifest"] == published["manifest"]
                && active["revision"] == published["body"]["revision"];
            if request["op"] == "stage" {
                let challenge = request["challenge"].as_str().unwrap_or("");
                if !Uuid::parse_str(challenge)
                    .is_ok_and(|v| !v.is_nil() && v.to_string() == challenge)
                {
                    return h.deny(scope, "BadSchema");
                }
                // A nonce binds this snapshot to a single read. A newly published revision
                // has no active row until the operator explicitly advances to one.
                let body = json!({
                    "schema":"bandplan.stage/1", "challenge":challenge,
                    "manifest":published["manifest"],"revision":published["body"]["revision"],
                    "epoch":published["body"]["epoch"],"sequence":state["show_seq"],
                    "slot":if matches { &active["slot"]["id"] } else { &Value::Null }
                });
                return Ok(signed(
                    key,
                    &json!({"manifest":host::hash(&body),"body":body}),
                ));
            }
            if !matches {
                return Ok(Value::Null);
            }
            let body = json!({
                "schema":"bandplan.activation/1",
                "manifest":active["manifest"],"revision":active["revision"],
                "epoch":published["body"]["epoch"],"sequence":active["sequence"],
                "slot":active["slot"]["id"]
            });
            Ok(signed(
                key,
                &json!({"manifest":host::hash(&body),"body":body}),
            ))
        }
        Some("bundle") if scope == "brunch" => {
            let current = h.projection(scope, "set")?;
            let published = &current["published"];
            Ok(if published.is_null() {
                Value::Null
            } else {
                signed(key, published)
            })
        }
        Some("send" | "test" | "assert") => {
            let Ok(c) = serde_json::from_value::<Command>(cmd.clone()) else {
                return h.deny(scope, "BadSchema");
            };
            if c.target_actor_id != target || c.scope_id != scope {
                return h.deny(scope, "PermissionDenied");
            }
            if c.operation_id == Uuid::nil() || c.expected_revision < 0 {
                return h.deny(scope, "BadSchema");
            }
            if request["op"] == "test" {
                return h.predict(scope, target, &c);
            }
            if request["op"] == "assert" {
                let Some(expected) = request["expected"].as_i64() else {
                    return h.deny(scope, "BadSchema");
                };
                return h.check(scope, target, &c, expected);
            }
            let lane = if c.action == "Cue" {
                Lane::Stage
            } else {
                Lane::Interactive
            };
            let receipt = h.submit(scope, &c, lane)?;
            if receipt["status"] != "accepted" {
                return Ok(receipt);
            }
            h.drain(scope)?;
            h.get_receipt(scope, &c.operation_id.to_string())
        }
        Some("control") => {
            let view = h.view(scope, target, 0)?;
            let predicate = view["breakpoint"].as_str();
            match request["mode"].as_str() {
                Some("pause") => h.control(scope, true, predicate)?,
                Some("step") if view["paused"] == true => {
                    h.step(scope, true)?;
                }
                Some("resume") => {
                    h.control(scope, false, None)?;
                    h.drain(scope)?;
                }
                Some("break") if view["paused"] == false => {
                    let Some(rule) = debug::compile(target, &request) else {
                        return h.deny(scope, "BadSchema");
                    };
                    h.control(scope, false, Some(&rule))?;
                }
                Some("clear") if view["paused"] == false => h.control(scope, false, None)?,
                _ => return h.deny(scope, "BadSchema"),
            }
            h.view(scope, target, 0)
        }
        _ => h.deny(scope, "BadSchema"),
    }
}

fn main() -> Result<()> {
    let dir = std::env::args_os()
        .nth(1)
        .ok_or("expected a dedicated studio directory")?;
    let dir = Path::new(&dir);
    let mut host = fixtures(dir)?;
    let key = signing_key(dir)?;
    let mut out = io::stdout().lock();
    // Only read bytes off-thread. The sole journal owner also handles dirty
    // actors when the editor goes idle with an open pipe.
    use std::sync::mpsc::{RecvTimeoutError, sync_channel};
    let (input, lines) = sync_channel(1);
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            if input.send(line).is_err() {
                break;
            }
        }
    });
    loop {
        let line = match lines.recv_timeout(host.snapshot_wait()?) {
            Ok(value) => value?,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        let response = if line.len() > 262144 {
            json!({"error":"BadSchema"})
        } else if let Ok(request) = serde_json::from_str::<Value>(&line) {
            match respond(&mut host, &key, request) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("studio error: {e}");
                    json!({"error":"StoreUnavailable"})
                }
            }
        } else {
            json!({"error":"BadSchema"})
        };
        writeln!(out, "{response}")?;
        out.flush()?;
    }
    Ok(())
}

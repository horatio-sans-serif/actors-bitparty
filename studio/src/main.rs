//! Local JSON line adapter. Ingress grants come from the host, never from a command.
mod actor;
mod assignment;
mod band;
mod debug;
mod directory;
use directory::Access;
mod gig;
mod host;
mod logic;
mod sealed;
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

#[cfg(test)]
fn fixtures(path: &Path) -> Result<Host> {
    fixtures_with(path, Access::Ordinary)
}
#[cfg(test)]
fn fixtures_with(path: &Path, access: Access) -> Result<Host> {
    configured(Host::open(path)?, access, None)
}
fn configured(mut h: Host, access: Access, grants: Option<sealed::Grants>) -> Result<Host> {
    h.grants = grants;
    h.directory = access;
    h.install(
        "brunch",
        "set",
        "bandplan.set/1",
        band::initial(),
        band::reduce,
    )?;
    h.install(
        "brunch",
        "gig",
        "bandplan.gig/1",
        gig::initial(),
        gig::reduce,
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
    h.install(
        "brunch",
        "mail",
        "bandplan.mail/1",
        json!({}),
        sealed::reduce,
    )?;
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
    if scope == "brunch" && request["target"] == "mail" {
        return sealed::route(h, key, &request);
    }
    let target = match request.get("target") {
        None => target,
        Some(v) if v == target => target,
        Some(v) if scope == "brunch" && v == "gig" => "gig",
        Some(v) if v == "logic" => "logic",
        _ => return h.deny(scope, "NoRoute"),
    };
    // A previously used owner journal must never expose private state through a
    // preview, replay, comparison or control response on an ordinary launch.
    if target == "gig"
        && h.directory == Access::Ordinary
        && !h.projection(scope, target)?["directory"].is_null()
    {
        return h.deny(scope, "PermissionDenied");
    }
    let cmd = &request["command"];
    match request["op"].as_str() {
        Some("state") => {
            let mut v = h.view(scope, target, request["cursor"].as_i64().unwrap_or(0))?;
            if scope == "brunch" {
                v["gigSchedule"] = json!(1);
            }
            if target == "logic" {
                v["handlerVersion"] = json!(2);
                v["handlerState"] = json!(1);
            }
            if target == "gig" && h.directory != Access::Ordinary {
                v["catalog"] = directory::catalog(h.directory, &v["state"]);
                v["catalog"]["inputs"] = assignment::catalog();
                v["catalog"]["gigAnnotations"] = json!(1);
            }
            if scope == "brunch" && target == "set" {
                v["revisionReview"] = json!(1);
                v["songMetadata"] = json!(1);
                v["songSections"] = json!(1);
                v["songAnnotations"] = json!(1);
                v["setAnnotations"] = json!(1);
                v["chordAnchors"] = json!(1);
            }
            v["diagnostics"] = h.diagnostics(scope)?;
            v["assertion"] = h.latest_check(scope, target)?;
            Ok(v)
        }
        Some("soundcheck") if scope == "brunch" && target == "gig" => {
            if h.directory == Access::Ordinary {
                return h.deny(scope, "PermissionDenied");
            }
            let gig = h.view(scope, target, 0)?;
            let show = h.projection(scope, "set")?;
            match assignment::soundcheck(&gig, &show["published"]) {
                Ok(body) => Ok(signed(
                    key,
                    &json!({"manifest":host::hash(&body),"body":body}),
                )),
                Err(code) => h.deny(scope, code),
            }
        }
        Some("receipt") => {
            let receipt = h.get_receipt(scope, request["id"].as_str().unwrap_or(""))?;
            // Receipt lookup is scoped by operation ID, so its route can omit
            // the actor. Apply the same owner check to the resolved target.
            if receipt["target"] == "mail" {
                return h.deny(scope, "PermissionDenied");
            }
            if receipt["target"] == "gig"
                && h.directory == Access::Ordinary
                && !h.projection(scope, "gig")?["directory"].is_null()
            {
                return h.deny(scope, "PermissionDenied");
            }
            Ok(receipt)
        }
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
        Some(op @ ("bundle" | "candidate")) if scope == "brunch" && target == "set" => {
            let current = h.projection(scope, "set")?;
            let published = &current[if op == "candidate" {
                "candidate"
            } else {
                "published"
            }];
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
            if c.target_actor_id != target || c.scope_id != scope || !h.directory.permits(&c) {
                return h.deny(scope, "PermissionDenied");
            }
            if c.operation_id == Uuid::nil() || c.expected_revision < 0 {
                return h.deny(scope, "BadSchema");
            }
            // Legacy Publish without a base is accepted only for the first show.
            // Previously journaled commands keep their original reducer semantics.
            // Check future revisions too so queued commands cannot bypass this rule.
            if scope == "brunch"
                && target == "set"
                && c.action == "Publish"
                && c.payload["basedOn"].is_null()
                && (request["op"] != "send"
                    || h.get_receipt(scope, &c.operation_id.to_string())?.is_null())
            {
                let current = h.view(scope, target, 0)?;
                if !current["state"]["published"].is_null()
                    || current["revision"] != c.expected_revision
                {
                    return h.deny_command(&c, "VersionConflict");
                }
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
            let lane = if band::stage_cue(&c) {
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
    let mut args = std::env::args_os().skip(1);
    let dir = args.next().ok_or("expected a dedicated studio directory")?;
    let dir = Path::new(&dir);
    let mode = args.next();
    if mode.as_deref() == Some(std::ffi::OsStr::new("--redrive-local")) {
        let mut parts = Vec::new();
        for arg in args {
            parts.push(
                arg.into_string()
                    .map_err(|_| "bad local delivery identity")?,
            );
        }
        let [scope, target, operation] = parts.as_slice() else {
            return Err("expected scope, actor and operation".into());
        };
        let id = Uuid::parse_str(operation)?;
        if !dir.join("studio.sqlite").is_file() {
            return Err("no source journal".into());
        }
        let mut h = Host::open(dir)?;
        if !host::feed::paired(&h) {
            return Err("no paired local feed".into());
        }
        let mut feed = host::feed::LocalFeed::open(&mut h, dir)?;
        if !feed.advance(&mut h, scope, target, Some(id))? {
            return Err("no eligible held delivery".into());
        }
        println!("Local delivery confirmed");
        return Ok(());
    }
    let enabled = mode.as_deref() == Some(std::ffi::OsStr::new("--local-feed"));
    let mut args = args.peekable();
    let grant_path = if enabled && args.peek().is_some_and(|v| v == "--note-grants") {
        args.next();
        Some(args.next().ok_or("missing note grants")?)
    } else {
        None
    };
    let access = match args.next().as_deref().and_then(|v| v.to_str()) {
        None => Access::Ordinary,
        Some("--directory-owner") if enabled => Access::Owner,
        Some("--venue-history") if enabled => Access::Retain,
        _ => return Err("unexpected directory option".into()),
    };
    if (mode.is_some() && !enabled) || args.next().is_some() {
        return Err("unexpected worker option".into());
    }
    let locked = Host::open(dir)?;
    let key = signing_key(dir)?;
    let grants = if let Some(p) = grant_path {
        let path = Path::new(&p);
        if path.is_symlink() || !path.is_file() || path.metadata()?.len() > 8192 {
            return Err("bad grants file".into());
        }
        Some(sealed::Grants::new(
            &key,
            serde_json::from_slice(&std::fs::read(path)?)?,
        )?)
    } else {
        None
    };
    let mut host = configured(locked, access, grants)?;
    let mut feed = if enabled {
        match host::feed::LocalFeed::open(&mut host, dir) {
            Ok(worker) => Some(worker),
            Err(_) if host::feed::paired(&host) => {
                eprintln!("Local recipient unavailable. Delivery is on hold.");
                host.feed_unavailable = true;
                None
            }
            Err(e) => return Err(e),
        }
    } else {
        None
    };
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
    let mut dispatch = true;
    loop {
        if dispatch || host::feed::due_in(feed.as_ref(), &host)?.is_zero() {
            dispatch = if let Some(f) = &mut feed {
                f.pass(&mut host)?
            } else {
                false
            };
        }
        let wait = host
            .snapshot_wait()?
            .min(host::feed::due_in(feed.as_ref(), &host)?);
        let line = match lines.recv_timeout(if dispatch {
            std::time::Duration::ZERO
        } else {
            wait
        }) {
            Ok(value) => value?,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        let response = if line.len() > 262144 {
            json!({"error":"BadSchema"})
        } else if let Ok(request) = serde_json::from_str::<Value>(&line) {
            dispatch |= matches!(request["op"].as_str(), Some("send" | "control"));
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

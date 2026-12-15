use super::*;
use crate::sealed;
use ed25519_dalek::{Signer, SigningKey};

fn public(s: &SigningKey) -> String {
    sealed::hex(&s.verifying_key().to_bytes())
}
fn sign(s: &SigningKey, data: Value) -> String {
    sealed::hex(&s.sign(data.to_string().as_bytes()).to_bytes())
}
fn setup(path: &std::path::Path) -> Result<(Host, SigningKey, SigningKey, SigningKey, Value)> {
    let mut h = fixtures(path)?;
    let publisher = signing_key(path)?;
    let owner = SigningKey::from_bytes(&[41; 32]);
    let player = SigningKey::from_bytes(&[42; 32]);
    let publish = cmd("Publish", json!({"profile":"brunch.synthetic/1"}), 0);
    assert_eq!(send(&mut h, &publish)?["status"], "committed");
    let show = h.projection("brunch", "set")?["published"].clone();
    let cue = cmd(
        "Cue",
        json!({"manifest":show["manifest"],"sequence":0,"preview":1,"slot":"slot-glass"}),
        1,
    );
    assert_eq!(send(&mut h, &cue)?["status"], "committed");
    let grants = json!({"schema":"brunch.grants/1","publisher":public(&publisher),
        "manifest":show["manifest"],"issued":h.clock.now()?,"owner":public(&owner),
        "players":[["Vocal",public(&player),"ab".repeat(422)]]});
    sealed::configure(&mut h, &publisher, grants.clone())?;
    Ok((h, publisher, owner, player, grants))
}
fn letter(owner: &SigningKey, g: &Value, slot: &str, rev: i64) -> Command {
    let mut c = cmd(
        "SealNote",
        json!({"grant":host::hash(g),"slot":slot,"role":"Vocal","cipher":"ab".repeat(384)}),
        rev,
    );
    c.target_actor_id = "mail".into();
    c.payload["signature"] = json!(sign(owner, sealed::message(&c)));
    c
}
fn read(player: &SigningKey, g: &Value, rev: i64) -> Value {
    let n = Uuid::new_v4().to_string();
    let b = json!([
        "brunch.read/1",
        host::hash(g),
        "Vocal",
        "slot-glass",
        n,
        rev
    ]);
    json!({"op":"inbox","scope":"brunch","target":"mail","command":{"message":b,"signature":sign(player,b.clone())}})
}
pub(super) fn actor() -> Result<()> {
    let tmp = Scratch::new();
    let (mut h, k, o, p, g) = setup(&tmp.0)?;
    let frozen = h.projection("brunch", "set")?;
    let a = letter(&o, &g, "slot-glass", 0);
    let r = send(&mut h, &a)?;
    assert_eq!(r["status"], "committed", "{r}");
    assert_eq!(r, send(&mut h, &a)?);
    let slot = frozen["rows"][0]["id"].as_str().unwrap();
    assert_eq!(
        send(&mut h, &letter(&o, &g, slot, 1))?["status"],
        "committed"
    );
    let mail = h.projection("brunch", "mail")?;
    assert_eq!(mail["letters"].as_array().unwrap().len(), 2);
    assert_eq!(
        respond(&mut h, &k, read(&p, &g, 1))?["error"],
        "PermissionDenied"
    );
    let reply = respond(&mut h, &k, read(&p, &g, 2))?;
    let v: Value = serde_json::from_str(reply["body"].as_str().unwrap())?;
    assert_eq!(v["letter"]["id"], a.operation_id.to_string());
    assert_eq!(v["letter"]["packet"], a.payload);
    assert_eq!(v["revision"], 2);
    assert_eq!(h.projection("brunch", "set")?, frozen);
    drop(h);
    let mut restored = fixtures(&tmp.0)?;
    let replay = restored.replay("brunch", "mail", i64::MAX)?;
    assert_eq!(replay["state"], mail);
    assert_eq!(replay["effects"], 0);
    assert_eq!(
        respond(&mut restored, &k, read(&p, &g, 2))?["error"],
        "PermissionDenied"
    );
    sealed::configure(&mut restored, &k, g)?;
    assert_eq!(send(&mut restored, &a)?, r);
    Ok(())
}
pub(super) fn guard() -> Result<()> {
    let tmp = Scratch::new();
    let (mut h, k, o, p, g) = setup(&tmp.0)?;
    let a = letter(&o, &g, "slot-glass", 0);
    let mut tests = vec![
        letter(&p, &g, "slot-glass", 0),
        letter(&o, &g, "missing", 0),
    ];
    for (key, v) in [
        ("role", json!("Guitar")),
        ("cipher", json!("00".repeat(384))),
        ("grant", json!("00".repeat(32))),
        ("extra", json!("unsealed")),
    ] {
        let mut b = a.clone();
        b.payload[key] = v;
        tests.push(b);
    }
    let mut b = a.clone();
    b.operation_id = Uuid::new_v4();
    tests.push(b);
    for c in tests {
        assert_eq!(send(&mut h, &c)?["error"], "PermissionDenied");
    }
    assert!(
        h.get_receipt("brunch", &a.operation_id.to_string())?
            .is_null()
    );
    for op in ["state", "replay", "control", "test", "assert"] {
        let v = respond(
            &mut h,
            &k,
            json!({"scope":"brunch","target":"mail","op":op,"command":a}),
        )?;
        assert_eq!(v["error"], "PermissionDenied");
    }
    assert_eq!(
        respond(&mut h, &k, read(&o, &g, 0))?["error"],
        "PermissionDenied"
    );
    let mut b = read(&p, &g, 0);
    b["command"]["message"][2] = json!("Guitar");
    assert_eq!(respond(&mut h, &k, b)?["error"], "PermissionDenied");
    let mut wrong = g.clone();
    wrong["players"][0][1] = g["owner"].clone();
    assert!(sealed::configure(&mut h, &k, wrong).is_err());
    assert_eq!(send(&mut h, &a)?["status"], "committed");
    let mut changed = a.clone();
    changed.payload["cipher"] = json!("01".repeat(384));
    changed.payload["signature"] = json!(sign(&o, sealed::message(&changed)));
    assert_eq!(send(&mut h, &changed)?["error"], "OperationConflict");
    assert_eq!(
        respond(
            &mut h,
            &k,
            json!({"scope":"brunch","op":"receipt","id":a.operation_id})
        )?["error"],
        "PermissionDenied"
    );
    assert_eq!(
        send(&mut h, &letter(&o, &g, "slot-glass", 0))?["error"],
        "VersionConflict"
    );
    Ok(())
}
pub(super) fn restart() -> Result<()> {
    for reason in 0..5 {
        let tmp = Scratch::new();
        let (mut h, k, o, _, g) = setup(&tmp.0)?;
        if reason == 1 {
            h.clock.test_now_ms = Some(g["issued"].as_i64().unwrap() + sealed::WINDOW - 1000);
        }
        let a = letter(&o, &g, "slot-glass", 0);
        assert_eq!(
            h.submit("brunch", &a, Lane::Interactive)?["status"],
            "accepted"
        );
        for _ in 0..3 {
            assert!(h.step("brunch", false)?);
        }
        if reason == 0 {
            drop(h);
            h = fixtures(&tmp.0)?;
        } else {
            match reason {
                1 => h.clock.test_now_ms = Some(g["issued"].as_i64().unwrap() + sealed::WINDOW),
                2 => {
                    let mut rotated = g.clone();
                    rotated["owner"] = json!(public(&SigningKey::from_bytes(&[56; 32])));
                    sealed::configure(&mut h, &k, rotated)?;
                }
                3 => {
                    h.db.execute("UPDATE actors SET state=json_set(state,'$.published.manifest','changed') WHERE id='set' AND scope='brunch'",[])?;
                }
                _ => {
                    h.clock.test_now_ms = Some(g["issued"].as_i64().unwrap() - 1);
                }
            }
            h.drain("brunch")?;
        }
        assert_eq!(
            h.get_receipt("brunch", &a.operation_id.to_string())?["status"],
            "rejected"
        );
        assert_eq!(h.projection("brunch", "mail")?, json!({}));
        assert_eq!(send(&mut h, &a)?["error"], "PermissionDenied");
    }
    Ok(())
}

pub(super) fn format() -> Result<()> {
    let tmp = Scratch::new();
    let (mut h, k, owner, player, mut g) = setup(&tmp.0)?;
    g["players"][0]
        .as_array_mut()
        .unwrap()
        .push(json!("brunch.sealed/2"));
    assert!(sealed::configure(&mut h, &k, g.clone()).is_err());
    g["schema"] = json!("brunch.grants/2");
    g["players"].as_array_mut().unwrap().push(json!([
        "Guitar",
        public(&SigningKey::from_bytes(&[43; 32])),
        "bc".repeat(422)
    ]));
    sealed::configure(&mut h, &k, g.clone())?;
    for version in [None, Some("brunch.sealed/3"), Some("brunch.sealed/1")] {
        let mut bad = g.clone();
        if let Some(tag) = version {
            bad["players"][0][3] = json!(tag);
        } else {
            bad["players"][0].as_array_mut().unwrap().pop();
        }
        assert!(sealed::configure(&mut h, &k, bad).is_err());
        let mut letter = letter(&owner, &g, "slot-glass", 0);
        if let Some(tag) = version {
            letter.payload["format"] = json!(tag);
        }
        letter.payload["signature"] = json!(sign(&owner, sealed::message(&letter)));
        assert_eq!(send(&mut h, &letter)?["error"], "PermissionDenied");
    }
    let mut a = letter(&owner, &g, "slot-glass", 0);
    a.payload["format"] = json!("brunch.sealed/2");
    assert_eq!(send(&mut h, &a)?["error"], "PermissionDenied");
    a.payload["signature"] = json!(sign(&owner, sealed::message(&a)));
    let saved = send(&mut h, &a)?;
    assert_eq!(saved["status"], "committed");
    assert_eq!(send(&mut h, &a)?, saved);
    let mut b = letter(&owner, &g, "slot-glass", 1);
    b.payload["role"] = json!("Guitar");
    b.payload["format"] = json!("brunch.sealed/2");
    b.payload["signature"] = json!(sign(&owner, sealed::message(&b)));
    assert_eq!(send(&mut h, &b)?["error"], "PermissionDenied");
    b.payload.as_object_mut().unwrap().remove("format");
    b.payload["signature"] = json!(sign(&owner, sealed::message(&b)));
    assert_eq!(send(&mut h, &b)?["status"], "committed");
    let reply = respond(&mut h, &k, read(&player, &g, 2))?;
    let body: Value = serde_json::from_str(reply["body"].as_str().unwrap())?;
    assert_eq!(body["letter"]["packet"], a.payload);
    assert_eq!(
        h.replay("brunch", "mail", i64::MAX)?["state"],
        h.projection("brunch", "mail")?
    );
    Ok(())
}

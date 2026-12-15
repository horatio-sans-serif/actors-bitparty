use super::*;

fn note(kind: &str, key: Value, order: usize) -> Value {
    json!({"op":"Save","target":{"kind":kind,"id":key},"order":order,"kind":"note","text":"Synthetic pickup cue","scope":"studio"})
}
fn operation(action: &str, rev: i64, revision: i64, change: Value) -> Command {
    cmd(
        action,
        json!({"song":"glass","revision":revision,"change":change}),
        rev,
    )
}
fn apply(h: &mut Host, c: &Command) -> Result<Value> {
    let predicted = h.predict("brunch", "set", c)?;
    let r = send(h, c)?;
    assert_eq!(r["status"], "committed", "{r}");
    assert_eq!(send(h, c)?, r);
    assert_eq!(r["digest"], predicted["digest"]);
    let state = h.projection("brunch", "set")?;
    assert_eq!(predicted["state"], state);
    Ok(state)
}
fn structured(h: &mut Host) -> Result<Value> {
    apply(
        h,
        &operation(
            "EditSection",
            0,
            1,
            json!({"op":"Start","kind":"chorus","name":""}),
        ),
    )
}
fn anchors(a: &Value) -> Vec<(&'static str, Value)> {
    let part = &a["parts"][0];
    vec![
        ("section", a["id"].clone()),
        ("part", part["id"].clone()),
        ("line", part["lines"][0]["id"].clone()),
        ("word", part["lines"][0]["words"][2].clone()),
    ]
}

pub(super) fn target() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let initial = structured(&mut h)?;
    let a = &initial["charts"]["glass"]["arrangement"];
    let mut targets = anchors(&a["sections"][0]);
    targets.extend([("song", json!("glass")), ("field", json!("originalArtist"))]);
    for (i, (kind, id)) in targets.iter().enumerate() {
        let mut item = note(kind, id.clone(), 6 - i);
        if i == 3 {
            item["kind"] = json!("cue");
        }
        let c = operation("EditAnnotation", i as i64 + 1, 2, item);
        let state = apply(&mut h, &c)?;
        assert_eq!(state["rows"], initial["rows"]);
        assert_eq!(state["studioAnnotations"][0]["id"], json!(c.operation_id));
    }
    let changed = apply(
        &mut h,
        &operation(
            "EditSection",
            7,
            2,
            json!({"op":"InsertWord","visit":a["order"][0]["id"],
        "line":targets[2].1,"after":"glass.w1","text":"blue"}),
        ),
    )?;
    let items = changed["studioAnnotations"].as_array().unwrap();
    assert_eq!(items.len(), 6);
    for (i, item) in items.iter().enumerate() {
        assert_eq!(item["order"], i + 1);
        let (kind, id) = &targets[5 - i];
        assert_eq!(item["target"], json!({"kind":kind,"id":id}));
    }
    assert_eq!(items[2]["kind"], "cue");
    assert_eq!(
        changed["charts"]["glass"]["arrangement"]["sections"][0]["parts"][0]["lines"][0]["words"]
            [3],
        "glass.w2"
    );
    assert!(changed.get("annotationOrphans").is_none());
    Ok(())
}

pub(super) fn copy() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let initial = structured(&mut h)?;
    let a = &initial["charts"]["glass"]["arrangement"];
    let v = &a["order"][0]["id"];
    for (i, (kind, id)) in anchors(&a["sections"][0]).into_iter().enumerate() {
        apply(
            &mut h,
            &operation("EditAnnotation", 1 + i as i64, 2, note(kind, id, i + 1)),
        )?;
    }
    let linked = apply(
        &mut h,
        &operation(
            "EditSection",
            5,
            2,
            json!({"op":"Repeat","visit":v,"mode":"shared"}),
        ),
    )?;
    assert_eq!(linked["studioAnnotations"].as_array().unwrap().len(), 4);
    let shared = &linked["charts"]["glass"]["arrangement"]["order"][1]["id"];
    let copied = apply(
        &mut h,
        &operation(
            "EditSection",
            6,
            3,
            json!({"op":"Repeat","visit":shared,"mode":"copy"}),
        ),
    )?;
    let split = apply(
        &mut h,
        &operation("EditSection", 7, 4, json!({"op":"Detach","visit":shared})),
    )?;
    for (state, n) in [(&copied, 2), (&split, 3)] {
        let items = state["studioAnnotations"].as_array().unwrap();
        assert_eq!(
            items
                .iter()
                .map(|a| a["id"].as_str().unwrap())
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            4 * n
        );
        for section in state["charts"]["glass"]["arrangement"]["sections"]
            .as_array()
            .unwrap()
        {
            for (k, id) in anchors(section) {
                assert_eq!(
                    items
                        .iter()
                        .filter(|a| a["target"] == json!({"kind":k,"id":id}))
                        .count(),
                    1
                );
            }
        }
    }
    let key = &split["charts"]["glass"]["arrangement"]["sections"][1]["id"];
    let changed = split["studioAnnotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["target"]["id"] == *key)
        .unwrap();
    let mut patch = note("section", key.clone(), 1);
    patch["id"] = changed["id"].clone();
    patch["text"] = json!("Short ending");
    let c = operation("EditAnnotation", 8, 5, patch);
    let edited = apply(&mut h, &c)?;
    assert_eq!(
        edited["studioAnnotations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|a| a["text"] == "Short ending")
            .count(),
        1
    );
    drop(h);
    let mut h = fixtures(&tmp.0)?;
    assert_eq!(send(&mut h, &c)?["revision"], 9);
    assert_eq!(h.projection("brunch", "set")?, edited);
    let undone = apply(
        &mut h,
        &cmd("UndoDraft", json!({"operation":c.operation_id}), 9),
    )?;
    assert_eq!(undone, split);
    assert_eq!(undone, h.replay("brunch", "set", i64::MAX)?["state"]);
    Ok(())
}

pub(super) fn guard() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let original = h.projection("brunch", "set")?;
    let valid = note("word", json!("glass.w2"), 1);
    for (field, bad) in [
        ("kind", json!("mystery")),
        ("scope", json!("stage")),
        ("order", json!(0)),
        ("order", json!(1000)),
        ("id", json!("invented")),
        ("text", json!("two\nlines")),
        ("text", json!(" ")),
        ("text", json!("é".repeat(181))),
        ("target", json!({"kind":"word","id":"cedar.w0"})),
        ("target", json!({"kind":"section","id":"glass.w1"})),
        ("target", json!({"kind":"field","id":"password"})),
        ("extra", json!(1)),
    ] {
        let mut change = valid.clone();
        change[field] = bad;
        assert_eq!(
            send(&mut h, &operation("EditAnnotation", 0, 1, change))?["status"],
            "rejected",
            "{field}"
        );
    }
    assert_eq!(
        send(&mut h, &operation("EditAnnotation", 0, 2, valid.clone()))?["error"],
        "VersionConflict"
    );
    assert_eq!(original, h.projection("brunch", "set")?);
    let create = operation("EditAnnotation", 0, 1, valid);
    let saved = apply(&mut h, &create)?;
    assert_eq!(saved["rows"], original["rows"]);
    let missing = apply(
        &mut h,
        &cmd("RemoveWord", json!({"song":"glass","word":"glass.w2"}), 1),
    )?;
    assert_eq!(missing["annotationOrphans"], json!([create.operation_id]));
    let publish = cmd("Publish", json!({"profile":"brunch.synthetic/1"}), 2);
    assert_eq!(send(&mut h, &publish)?["error"], "MissingAnchor");
    let mut fixed = note("word", json!("glass.w3"), 1);
    fixed["id"] = json!(create.operation_id);
    let repaired = apply(&mut h, &operation("EditAnnotation", 2, 2, fixed))?;
    assert!(repaired.get("annotationOrphans").is_none());
    let published = apply(
        &mut h,
        &cmd("Publish", json!({"profile":"brunch.synthetic/1"}), 3),
    )?;
    let body = published["published"]["body"].to_string();
    for k in [
        "Synthetic pickup cue",
        "studioAnnotations",
        &create.operation_id.to_string(),
    ] {
        assert!(!body.contains(k));
    }
    let gone = apply(
        &mut h,
        &operation(
            "EditAnnotation",
            4,
            2,
            json!({"op":"Remove","id":create.operation_id}),
        ),
    )?;
    assert!(gone.get("studioAnnotations").is_none());
    assert_eq!(gone["published"], published["published"]);
    Ok(())
}

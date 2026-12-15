use super::*;

fn request(rev: i64, action: &str, change: Value) -> Command {
    cmd(
        action,
        json!({"song":"glass","revision":rev+1,"change":change}),
        rev,
    )
}
fn put(word: &str, chord: &str, offset: usize) -> Value {
    json!({"op":"Place","word":word,"chord":chord,"offset":offset})
}
fn create() -> Value {
    json!({"op":"Start","kind":"verse","name":""})
}
fn apply(h: &mut Host, c: &Command) -> Result<Value> {
    let prediction = h.predict("brunch", "set", c)?;
    let result = send(h, c)?;
    assert_eq!(result["status"], "committed", "{result}");
    assert_eq!(result["digest"], prediction["digest"]);
    assert_eq!(send(h, c)?, result);
    let state = h.projection("brunch", "set")?;
    assert_eq!(prediction["state"], state);
    Ok(state["charts"]["glass"].clone())
}
fn section(h: &mut Host, rev: i64, change: Value) -> Result<Value> {
    apply(h, &request(rev, "EditSection", change))
}
pub(super) fn target() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let a = section(&mut h, 0, create())?;
    let visit = &a["arrangement"]["order"][0]["id"];
    let line = &a["arrangement"]["sections"][0]["parts"][0]["lines"][0]["id"];
    let update = |text: &str| json!({"op":"SetWord","visit":visit,"line":line,"word":"glass.w1","text":text,"left":" ","right":" "});
    section(&mut h, 1, update("e\u{301}toile"))?;
    let c = request(2, "EditChord", put("glass.w1", "G7", 5));
    let chart = apply(&mut h, &c)?;
    let marker = json!({"id":c.operation_id,"offset":5});
    assert_eq!(chart["chordAnchors"]["glass.w1"], marker);
    // Six user-perceived characters, seven Unicode scalars.
    assert_eq!(
        send(&mut h, &request(3, "EditChord", put("glass.w1", "A", 6)))?["error"],
        "ChordOffset"
    );
    assert_eq!(
        send(&mut h, &request(3, "EditSection", update("star")))?["error"],
        "ChordOffset"
    );
    assert_eq!(h.projection("brunch", "set")?["charts"]["glass"], chart);
    let inserted = section(
        &mut h,
        3,
        json!({"op":"InsertWord","visit":visit,"line":line,"after":"glass.w0","text":"blue"}),
    )?;
    assert_eq!(inserted["chordAnchors"]["glass.w1"], marker);
    let second = section(
        &mut h,
        4,
        json!({"op":"AddSection","kind":"solo","name":"","content":{"type":"Instrumental","bar":1,"beat":1,"text":"Hold","chord":"Am"}}),
    )?;
    let moved = section(
        &mut h,
        5,
        json!({"op":"Move","visit":second["arrangement"]["order"][1]["id"],"before":visit}),
    )?;
    assert_eq!(moved["chordAnchors"], chart["chordAnchors"]);
    section(
        &mut h,
        6,
        json!({"op":"RemoveWord","visit":visit,"line":line,"word":"glass.w1"}),
    )?;
    assert_eq!(
        h.projection("brunch", "set")?["orphans"],
        json!([{"id":"glass.w1","song":"glass","chord":"G7"}])
    );
    assert_eq!(
        send(
            &mut h,
            &cmd("Publish", json!({"profile":"brunch.synthetic/1"}), 7)
        )?["error"],
        "MissingAnchor"
    );
    let mut repair = put("glass.w2", "G7", 1);
    repair["orphan"] = json!("glass.w1");
    let repaired = apply(&mut h, &request(7, "EditChord", repair))?;
    assert_eq!(
        repaired["chordAnchors"],
        json!({"glass.w2":{"id":c.operation_id,"offset":1}})
    );
    assert_eq!(repaired["chords"], json!({"glass.w2":"G7"}));
    apply(
        &mut h,
        &cmd("Publish", json!({"profile":"brunch.synthetic/1"}), 8),
    )?;
    let p = h.projection("brunch", "set")?;
    let body = &p["published"]["body"];
    assert_eq!(body["schema"], "bandplan.show/5");
    assert_eq!(body["rows"][1]["chart"], repaired);
    assert_eq!(body["rows"][1]["pin"], hash(&repaired));
    assert!(repaired.get("summary").is_none());
    Ok(())
}
pub(super) fn repeat() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let original = apply(&mut h, &request(0, "EditChord", put("glass.w1", "Am", 3)))?;
    let a = section(&mut h, 1, create())?;
    let visit = &a["arrangement"]["order"][0]["id"];
    let repeat = |mode: &str| json!({"op":"Repeat","visit":visit,"mode":mode});
    let shared = section(&mut h, 2, repeat("shared"))?;
    assert_eq!(shared["chordAnchors"], original["chordAnchors"]);
    let copy = section(&mut h, 3, repeat("copy"))?;
    let other = copy["arrangement"]["sections"][1]["parts"][0]["lines"][0]["words"][1]
        .as_str()
        .unwrap();
    assert_ne!(
        copy["chordAnchors"][other]["id"],
        copy["chordAnchors"]["glass.w1"]["id"]
    );
    let detached = section(&mut h, 4, json!({"op":"Detach","visit":visit}))?;
    let all = detached["chordAnchors"].as_object().unwrap();
    assert_eq!(all.len(), 3);
    assert!(all.values().all(|m| m["offset"] == 3));
    assert_eq!(
        all.values()
            .map(|m| m["id"].as_str().unwrap())
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        3
    );
    let edit = request(5, "EditChord", put(other, "C", 1));
    let changed = apply(&mut h, &edit)?;
    assert_eq!(
        changed["chordAnchors"][other]["id"],
        copy["chordAnchors"][other]["id"]
    );
    assert_eq!(
        changed["chordAnchors"]["glass.w1"],
        original["chordAnchors"]["glass.w1"]
    );
    assert_eq!(changed["chords"][other], "C");
    assert_eq!(changed["chords"]["glass.w1"], "Am");
    drop(h);
    let mut h = fixtures(&tmp.0)?;
    assert_eq!(send(&mut h, &edit)?["revision"], 6);
    let restored = apply(
        &mut h,
        &cmd("UndoDraft", json!({"operation":edit.operation_id}), 6),
    )?;
    let mut expected = detached;
    expected["revision"] = json!(8);
    assert_eq!(restored, expected);
    assert_eq!(
        h.replay("brunch", "set", i64::MAX)?["state"],
        h.projection("brunch", "set")?
    );
    Ok(())
}
pub(super) fn guard() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let before = h.projection("brunch", "set")?;
    assert_eq!(
        hash(&before),
        "9105bd968377f7b7f3229fe4f8cbe7d97ed3fb384c755ec3a8fbcdb9a3addf96"
    );
    let mut stale = request(0, "EditChord", put("glass.w0", "Am", 1));
    stale.payload["revision"] = json!(4);
    assert_eq!(send(&mut h, &stale)?["error"], "VersionConflict");
    for change in [
        put("glass.w2", "Bm", 2),
        put("glass.w2", "", 0),
        put("glass.w2", "A\nB", 0),
        put("glass.w1", "G", 0),
        put("cedar.w1", "Am", 0),
        put("glass.w0", " too long or blank ", 1),
        json!({"op":"Place","word":"glass.w2","chord":"A","offset":-1}),
        json!({"op":"Remove","word":"glass.w0"}),
        json!({"op":"Place","word":"glass.w2","chord":"A","offset":0.1}),
        json!({"op":"Place","word":"glass.w2","chord":"A","offset":0,"summary":"A"}),
    ] {
        assert_eq!(
            send(&mut h, &request(0, "EditChord", change))?["status"],
            "rejected"
        );
    }
    assert_eq!(h.projection("brunch", "set")?, before);
    apply(&mut h, &request(0, "EditChord", put("glass.w0", "A", 2)))?;
    assert_eq!(
        send(
            &mut h,
            &cmd(
                "AttachChord",
                json!({"song":"glass","word":"glass.w0","chord":"Em"}),
                1
            )
        )?["error"],
        "UseChordEditor"
    );
    apply(
        &mut h,
        &cmd("RemoveWord", json!({"song":"glass","word":"glass.w0"}), 1),
    )?;
    let mut collision = put("glass.w1", "A", 0);
    collision["orphan"] = json!("glass.w0");
    assert_eq!(
        send(&mut h, &request(2, "EditChord", collision))?["error"],
        "AnchorConflict"
    );
    let stripped = apply(
        &mut h,
        &request(2, "EditChord", json!({"op":"Remove","word":"glass.w0"})),
    )?;
    assert!(stripped.get("chordAnchors").is_none());
    apply(&mut h, &cmd("Publish", json!({}), 3))?;
    assert_eq!(
        h.projection("brunch", "set")?["published"]["body"]["schema"],
        "bandplan.show/1"
    );
    Ok(())
}

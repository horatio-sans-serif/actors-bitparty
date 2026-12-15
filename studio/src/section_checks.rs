use super::*;

fn request(rev: i64, change: Value) -> Command {
    cmd(
        "EditSection",
        json!({"song":"glass","revision":rev+1,"change":change}),
        rev,
    )
}
fn act(h: &mut Host, rev: i64, change: Value) -> Result<Value> {
    let c = request(rev, change);
    let prediction = h.predict("brunch", "set", &c)?;
    let result = send(h, &c)?;
    assert_eq!(result["status"], "committed", "{result}");
    assert_eq!(prediction["digest"], result["digest"]);
    assert_eq!(send(h, &c)?, result);
    let state = h.projection("brunch", "set")?;
    assert_eq!(prediction["state"], state);
    Ok(state["charts"]["glass"].clone())
}
fn start() -> Value {
    json!({"op":"Start","kind":"verse","name":""})
}
fn music(v: &Value) -> Value {
    json!({"op":"AddPart","visit":v,"content":{"type":"Instrumental","bar":4,"beat":1,"text":"Break","chord":"G"}})
}
pub(super) fn order() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let c = act(&mut h, 0, start())?;
    let a = &c["arrangement"];
    let v = &a["order"][0]["id"];
    let p = &a["sections"][0]["parts"][0];
    let old = &p["lines"][0];
    assert_eq!(
        old["words"],
        json!(["glass.w0", "glass.w1", "glass.w2", "glass.w3", "glass.w4"])
    );
    let c = act(
        &mut h,
        1,
        json!({"op":"AddLine","visit":v,"part":p["id"],"text":"  «Écho»,  go—now! "}),
    )?;
    let line = &c["arrangement"]["sections"][0]["parts"][0]["lines"][1];
    assert_eq!(line["gaps"], json!(["  «", "»,  ", "—", "! "]));
    assert_eq!(c["words"][5]["text"], "Écho");
    act(
        &mut h,
        2,
        json!({"op":"MoveLine","visit":v,"part":p["id"],"line":line["id"],"before":old["id"]}),
    )?;
    let c = act(&mut h, 3, music(v))?;
    let part = &c["arrangement"]["sections"][0]["parts"][1]["id"];
    act(
        &mut h,
        4,
        json!({"op":"SaveCue","visit":v,"part":part,"bar":1,"beat":4,"text":"Lift","chord":""}),
    )?;
    let c = act(
        &mut h,
        5,
        json!({"op":"MovePart","visit":v,"part":part,"before":p["id"]}),
    )?;
    let parts = &c["arrangement"]["sections"][0]["parts"];
    assert_eq!(parts[0]["cues"][0]["text"], "Lift");
    assert_eq!(parts[0]["cues"][1]["bar"], 4);
    assert_eq!(parts[1]["lines"], json!([line, old]));
    let c = act(
        &mut h,
        6,
        json!({"op":"AddSection","kind":"custom","name":"Tag","content":{"type":"Lyrics","text":"Home."}}),
    )?;
    let other = &c["arrangement"]["order"][1];
    let c = act(
        &mut h,
        7,
        json!({"op":"Move","visit":other["id"],"before":v}),
    )?;
    assert_eq!(c["arrangement"]["order"], json!([other, a["order"][0]]));
    assert_eq!(c["arrangement"]["sections"][0]["parts"], *parts);
    assert_eq!(
        h.replay("brunch", "set", i64::MAX)?["state"],
        h.projection("brunch", "set")?
    );
    Ok(())
}
pub(super) fn repeat() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let a = act(&mut h, 0, start())?;
    let v = &a["arrangement"]["order"][0]["id"];
    act(&mut h, 1, music(v))?;
    let a = act(&mut h, 2, json!({"op":"Repeat","visit":v,"mode":"shared"}))?;
    let visits = &a["arrangement"]["order"];
    let shared = &visits[1]["id"];
    assert_eq!(visits[0]["section"], visits[1]["section"]);
    assert_ne!(v, shared);
    let a = act(
        &mut h,
        3,
        json!({"op":"Repeat","visit":shared,"mode":"copy"}),
    )?;
    let first = &a["arrangement"]["sections"][0];
    let other = &a["arrangement"]["sections"][1];
    for path in [
        "/id",
        "/parts/0/id",
        "/parts/0/lines/0/id",
        "/parts/0/lines/0/words/1",
        "/parts/1/id",
        "/parts/1/cues/0/id",
    ] {
        assert_ne!(first.pointer(path).unwrap(), other.pointer(path).unwrap());
    }
    let word = other["parts"][0]["lines"][0]["words"][1].as_str().unwrap();
    assert_eq!(a["chords"][word], "G");
    let l = &first["parts"][0]["lines"][0]["id"];
    let a = act(
        &mut h,
        4,
        json!({"op":"InsertWord","visit":shared,"line":l,"after":"glass.w0","text":"blue"}),
    )?;
    assert_eq!(
        a["arrangement"]["sections"][0]["parts"][0]["lines"][0]["words"][2],
        "glass.w1"
    );
    assert_eq!(a["chords"]["glass.w1"], "G");
    assert_eq!(a["arrangement"]["sections"][1], *other);
    let change = request(5, json!({"op":"Detach","visit":shared}));
    let result = send(&mut h, &change)?;
    assert_eq!(result["status"], "committed");
    drop(h);
    let mut h = fixtures(&tmp.0)?;
    let split = h.projection("brunch", "set")?;
    let order = &split["charts"]["glass"]["arrangement"]["order"];
    assert_eq!(order[1]["id"], *shared);
    assert_ne!(order[1]["section"], order[0]["section"]);
    assert_eq!(send(&mut h, &change)?, result);
    assert_eq!(
        send(
            &mut h,
            &cmd("UndoDraft", json!({"operation":change.operation_id}), 6)
        )?["status"],
        "committed"
    );
    let mut expected = a.clone();
    expected["revision"] = json!(8);
    let final_state = h.projection("brunch", "set")?;
    assert_eq!(final_state["charts"]["glass"], expected);
    assert_eq!(final_state, h.replay("brunch", "set", i64::MAX)?["state"]);
    Ok(())
}
pub(super) fn guard() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    assert_eq!(
        hash(&h.projection("brunch", "set")?),
        "9105bd968377f7b7f3229fe4f8cbe7d97ed3fb384c755ec3a8fbcdb9a3addf96"
    );
    let a = act(&mut h, 0, start())?;
    let v = &a["arrangement"]["order"][0]["id"];
    let part = &a["arrangement"]["sections"][0]["parts"][0];
    let l = &part["lines"][0]["id"];
    let before = h.projection("brunch", "set")?;
    for change in [
        start(),
        json!({"op":"Repeat","visit":v,"mode":"bad"}),
        json!({"op":"Remove","visit":v}),
        json!({"op":"Detach","visit":v}),
        json!({"op":"Rename","visit":v,"kind":"custom","name":""}),
        json!({"op":"AddPart","visit":v,"content":{"type":"Instrumental","bar":0,"beat":1,"text":"x","chord":""}}),
        json!({"op":"InsertWord","visit":v,"line":l,"after":"cedar.w0","text":"test"}),
        json!({"op":"AddLine","visit":v,"part":part["id"],"text":"a ".repeat(252)}),
        json!({"op":"AddLine","visit":v,"part":part["id"],"text":"\n"}),
        json!({"op":"RemoveWord","visit":v,"line":l,"word":"cedar.w1"}),
        json!({"op":"SaveCue","visit":v,"part":part["id"],"bar":1,"beat":1,"text":"x","chord":""}),
        json!({"op":"SetWord","visit":v,"line":l,"word":"glass.w1","text":"morning","left":"X","right":" "}),
    ] {
        assert_eq!(
            send(&mut h, &request(1, change.clone()))?["status"],
            "rejected",
            "{change}"
        );
    }
    let mut stale = request(1, music(v));
    stale.payload["revision"] = json!(1);
    assert_eq!(send(&mut h, &stale)?["error"], "VersionConflict");
    assert_eq!(
        send(&mut h, &request(0, music(v)))?["error"],
        "VersionConflict"
    );
    assert_eq!(
        send(
            &mut h,
            &cmd("RemoveWord", json!({"song":"glass","word":"glass.w1"}), 1)
        )?["error"],
        "UseSections"
    );
    assert_eq!(before, h.projection("brunch", "set")?);
    act(
        &mut h,
        1,
        json!({"op":"RemoveWord","visit":v,"line":l,"word":"glass.w1"}),
    )?;
    assert_eq!(
        h.projection("brunch", "set")?["orphans"],
        json!([{"song":"glass","chord":"G","id":"glass.w1"}])
    );
    let profile = json!({"profile":"brunch.synthetic/1"});
    assert_eq!(
        send(&mut h, &cmd("Publish", profile.clone(), 2))?["error"],
        "MissingAnchor"
    );
    assert_eq!(
        send(
            &mut h,
            &cmd(
                "AttachChord",
                json!({"song":"glass","word":"glass.w2","orphan":"glass.w1","chord":"G"}),
                2
            )
        )?["status"],
        "committed"
    );
    assert_eq!(
        send(&mut h, &cmd("Publish", profile, 3))?["status"],
        "committed"
    );
    let state = h.projection("brunch", "set")?;
    assert_eq!(state["published"]["body"]["schema"], "bandplan.show/4");
    assert_eq!(state["rows"][1]["chart"]["chords"], json!({"glass.w2":"G"}));
    Ok(())
}

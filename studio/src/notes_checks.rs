use super::*;

fn save(role: &str, slot: Option<&str>, notes: Value) -> Value {
    json!({"role":role,"layer":if slot.is_some() {"slot"} else {"show"},"slot":slot,"notes":notes})
}
fn apply(h: &mut Host, action: &str, payload: Value, rev: i64) -> Result<String> {
    let c = cmd(action, payload, rev);
    let ghost = h.predict("brunch", "set", &c)?;
    let receipt = send(h, &c)?;
    assert_eq!(receipt["status"], "committed", "{receipt}");
    assert_eq!(receipt["digest"], ghost["digest"]);
    Ok(c.operation_id.to_string())
}
fn defaults() -> Value {
    save(
        "guitar",
        None,
        json!({"capo":3,"tuning":"Standard","instrument":{"category":"Guitar"}}),
    )
}
fn singer() -> Value {
    save(
        "singer",
        Some("slot-glass"),
        json!({"entrance":"After two bars","phrasing":"Hold the last word"}),
    )
}
pub(super) fn fields() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    apply(&mut h, "SaveNotes", defaults(), 0)?;
    apply(&mut h, "SaveNotes", singer(), 1)?;
    apply(
        &mut h,
        "SaveNotes",
        save(
            "guitar",
            Some("slot-glass"),
            json!({"capo":0,"instrument":{"id":"brunch.nylon"}}),
        ),
        2,
    )?;
    let id = apply(&mut h, "Duplicate", json!({"slot":"slot-glass"}), 3)?;
    apply(&mut h, "Move", json!({"slot":id,"before":"slot-glass"}), 4)?;
    let before = h.projection("brunch", "set")?;
    let rows = &before["rows"];
    assert_eq!(rows[1]["id"], id);
    assert_eq!(rows[1]["pin"], rows[2]["pin"]);
    assert_eq!(rows[1]["notes"], rows[2]["notes"]);
    assert_eq!(
        rows[1]["notes"]["guitar"],
        json!({"capo":0,"tuning":"Standard","instrument":{"id":"brunch.nylon"}})
    );
    apply(
        &mut h,
        "SaveNotes",
        save("guitar", Some(&id), json!({"tuning":"Drop D"})),
        5,
    )?;
    let clear = apply(&mut h, "SaveNotes", save("singer", Some(&id), json!({})), 6)?;
    let after = h.projection("brunch", "set")?;
    assert_eq!(
        after["rows"][1]["notes"],
        json!({"guitar":{"capo":3,"tuning":"Drop D","instrument":{"category":"Guitar"}}})
    );
    assert_eq!(after["rows"][2], rows[2]);
    assert!(after["slots"][1]["notes"].get("singer").is_none());
    drop(h);
    let mut h = fixtures(&tmp.0)?;
    assert_eq!(h.projection("brunch", "set")?, after);
    apply(&mut h, "UndoDraft", json!({"operation":clear}), 7)?;
    let undone = h.projection("brunch", "set")?;
    assert_eq!(undone["rows"][1]["notes"]["singer"], singer()["notes"]);
    let clear = apply(&mut h, "SaveNotes", save("guitar", None, json!({})), 8)?;
    assert!(h.projection("brunch", "set")?.get("notes").is_none());
    apply(&mut h, "UndoDraft", json!({"operation":clear}), 9)?;
    assert_eq!(h.replay("brunch", "set", i64::MAX)?["state"], undone);
    Ok(())
}

pub(super) fn pin() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let profile = json!({"profile":"brunch.synthetic/1"});
    // Measured on the unmodified ec63795 binary, with no note fields on the wire.
    assert_eq!(
        hash(&h.projection("brunch", "set")?),
        "9105bd968377f7b7f3229fe4f8cbe7d97ed3fb384c755ec3a8fbcdb9a3addf96"
    );
    apply(
        &mut h,
        "SetReverb",
        json!({"slot":"slot-glass","wet":50}),
        0,
    )?;
    apply(&mut h, "Publish", profile.clone(), 1)?;
    assert_eq!(
        hash(&h.projection("brunch", "set")?),
        "f356e957f87bbf7aff2fa778805d60dfa6e578cf5dcf87a6503b4a4646898018"
    );
    apply(
        &mut h,
        "SaveScene",
        json!({"layer":"show","slot":null,"line":"brunch.guitar","field":"mute","value":true}),
        2,
    )?;
    apply(&mut h, "Publish", profile.clone(), 3)?;
    assert_eq!(
        hash(&h.projection("brunch", "set")?),
        "5db8b0442449db884e52f18612113670ff002de5000db997e8583119040a3722"
    );
    apply(&mut h, "SaveNotes", defaults(), 4)?;
    apply(&mut h, "SaveNotes", singer(), 5)?;
    assert_eq!(
        send(&mut h, &cmd("Publish", json!({}), 6))?["error"],
        "UnknownProfile"
    );
    apply(&mut h, "Publish", profile, 6)?;
    let pinned = h.projection("brunch", "set")?["published"].clone();
    assert_eq!(pinned["body"]["schema"], "bandplan.show/3");
    assert_eq!(pinned["manifest"], hash(&pinned["body"]));
    apply(
        &mut h,
        "SaveNotes",
        save("singer", Some("slot-glass"), json!({})),
        7,
    )?;
    apply(
        &mut h,
        "Cue",
        json!({"slot":"slot-glass","manifest":pinned["manifest"],"preview":7,"sequence":0}),
        8,
    )?;
    let live = h.projection("brunch", "set")?;
    assert_eq!(live["published"], pinned);
    assert_eq!(
        live["active"]["slot"]["notes"],
        json!({"guitar":defaults()["notes"],"singer":singer()["notes"]})
    );
    assert_eq!(
        live["active"]["mix"]["defaults"]["brunch.guitar"]["mute"],
        true
    );
    assert!(live["rows"][1]["notes"].get("singer").is_none());
    assert_eq!(h.replay("brunch", "set", i64::MAX)?["state"], live);
    Ok(())
}

pub(super) fn guard() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    apply(&mut h, "SaveNotes", defaults(), 0)?;
    let state = h.projection("brunch", "set")?;
    let mut bad = vec![
        save("mixer", None, json!({})),
        save("singer", None, json!({"entrance":"\u{202e}text"})),
        save("singer", None, json!({"phrasing":"é".repeat(49)})),
        save("singer", None, json!({"email":"absent"})),
        save("singer", None, json!({"capo":0})),
        json!({"role":"guitar","layer":"show","slot":"slot-glass","notes":{}}),
        json!({"role":"guitar","layer":"slot","notes":{}}),
        json!({"role":"singer","layer":"show"}),
    ];
    for v in [
        json!({"capo":25}),
        json!({"capo":-1}),
        json!({"capo":false}),
        json!({"capo":null}),
        json!({"tuning":""}),
        json!({"tuning":"a\nb"}),
        json!({"tuning":"x".repeat(41)}),
        json!({"instrument":{"id":"unknown"}}),
        json!({"instrument":{"id":"brunch.steel","category":"Guitar"}}),
        json!({"instrument":{"category":"Unknown"}}),
        json!(null),
        json!([]),
    ] {
        bad.push(save("guitar", None, v));
    }
    for v in bad {
        assert_eq!(
            send(&mut h, &cmd("SaveNotes", v.clone(), 1))?["error"],
            "BadSchema",
            "{v}"
        );
    }
    assert_eq!(
        send(
            &mut h,
            &cmd("SaveNotes", save("singer", Some("lost"), json!({})), 1)
        )?["error"],
        "MissingSlot"
    );
    assert_eq!(
        send(&mut h, &cmd("SaveNotes", singer(), 0))?["error"],
        "VersionConflict"
    );
    assert_eq!(h.projection("brunch", "set")?, state);
    Ok(())
}

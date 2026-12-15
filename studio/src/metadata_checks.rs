use super::*;

fn edit_song(set: i64, song: i64, patch: Value) -> Command {
    cmd(
        "EditMetadata",
        json!({"song":"glass","revision":song,"patch":patch}),
        set,
    )
}
fn apply(h: &mut Host, c: &Command) -> Result<Value> {
    let test = h.predict("brunch", "set", c)?;
    let result = send(h, c)?;
    assert_eq!(result["status"], "committed", "{result}");
    assert_eq!(result["digest"], test["digest"]);
    assert_eq!(h.projection("brunch", "set")?, test["state"]);
    Ok(result)
}
pub(super) fn patch() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    let copy = cmd("Duplicate", json!({"slot":"slot-glass"}), 0);
    apply(&mut h, &copy)?;
    apply(
        &mut h,
        &cmd("SetTempo", json!({"slot":copy.operation_id,"bpm":92}), 1),
    )?;
    apply(
        &mut h,
        &cmd("SetReverb", json!({"slot":copy.operation_id,"wet":0}), 2),
    )?;
    let before = h.projection("brunch", "set")?;
    let patch = json!({"title":"Sea Glass II","bpm":108,"originalArtist":"Écho","key":"B♭ minor","year":2026,"copyright":"© Demo","provenance":"Draft A","notes":"Desk only\nTest"});
    apply(&mut h, &edit_song(3, 1, patch.clone()))?;
    let after = h.projection("brunch", "set")?;
    assert_eq!(after["slots"], before["slots"]);
    assert_eq!(after["rows"][0], before["rows"][0]);
    let mut public = patch.clone();
    public.as_object_mut().unwrap().remove("notes");
    let mut expected = before["charts"]["glass"].clone();
    expected
        .as_object_mut()
        .unwrap()
        .extend(public.as_object().unwrap().clone());
    expected["revision"] = json!(2);
    assert_eq!(after["studioNotes"]["glass"], patch["notes"]);
    for (i, tempo) in [(1, 108), (2, 92)] {
        let mut row = before["rows"][i].clone();
        row["pin"] = json!(hash(&expected));
        row["chart"] = expected.clone();
        row["bpm"] = json!(tempo);
        assert_eq!(after["rows"][i], row);
    }
    apply(
        &mut h,
        &edit_song(4, 2, json!({"year":null,"notes":null,"copyright":null})),
    )?;
    let clear = h.projection("brunch", "set")?;
    let chart = &clear["charts"]["glass"];
    assert!(
        clear.get("studioNotes").is_none()
            && chart.get("year").is_none()
            && chart.get("copyright").is_none()
    );
    assert_eq!(chart["originalArtist"], "Écho");
    assert_eq!(chart["provenance"], "Draft A");
    assert_eq!(chart["revision"], 3);
    Ok(())
}

pub(super) fn guard() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    apply(&mut h, &edit_song(0, 1, json!({"title":"Draft B"})))?;
    let saved = h.projection("brunch", "set")?;
    for patch in [
        json!({}),
        json!({"title":"Draft B"}),
        json!({"title":null}),
        json!({"title":" "}),
        json!({"title":"a\nb"}),
        json!({"title":"\u{202e}Demo"}),
        json!({"notes":"\u{200b}"}),
        json!({"key":"C#mmm"}),
        json!({"key":"H"}),
        json!({"key":null}),
        json!({"originalArtist":false}),
        json!({"notes":"é".repeat(501)}),
        json!({"copyright":"X".repeat(241)}),
        json!({"provenance":[]}),
        json!({"bpm":true}),
        json!({"bpm":"97"}),
        json!({"bpm":19}),
        json!({"bpm":401}),
        json!({"bpm":105,"year":1}),
        json!({"year":10000}),
        json!({"year":2000.5}),
        json!({"artist":"x"}),
        json!({"revision":5}),
        json!({"words":[]}),
        json!({"notes":null}),
    ] {
        assert_eq!(
            send(&mut h, &edit_song(1, 2, patch.clone()))?["error"],
            "BadSchema",
            "{patch}"
        );
    }
    for c in [
        edit_song(0, 2, json!({"year":2026})),
        edit_song(1, 1, json!({"year":2026})),
    ] {
        assert_eq!(send(&mut h, &c)?["error"], "VersionConflict");
    }
    let mut c = edit_song(1, 2, json!({"year":2026}));
    c.payload["song"] = json!("slot-glass");
    assert_eq!(send(&mut h, &c)?["error"], "MissingChart");
    let mut c = edit_song(1, 2, json!({"year":2026}));
    c.target_actor_id = "gig".into();
    assert_eq!(send(&mut h, &c)?["status"], "rejected");
    assert_eq!(saved, h.projection("brunch", "set")?);
    Ok(())
}

pub(super) fn history() -> Result<()> {
    let tmp = Scratch::new();
    let mut h = fixtures(&tmp.0)?;
    assert_eq!(
        hash(&h.projection("brunch", "set")?),
        "9105bd968377f7b7f3229fe4f8cbe7d97ed3fb384c755ec3a8fbcdb9a3addf96"
    );
    apply(&mut h, &edit_song(0, 1, json!({"notes":"Studio A"})))?;
    apply(
        &mut h,
        &cmd("Publish", json!({"profile":"brunch.synthetic/1"}), 1),
    )?;
    let pin = h.projection("brunch", "set")?["published"]["manifest"].clone();
    apply(
        &mut h,
        &cmd(
            "Cue",
            json!({"slot":"slot-glass","manifest":pin,"preview":2,"sequence":0}),
            2,
        ),
    )?;
    let mut before = h.projection("brunch", "set")?;
    assert!(!before["published"].to_string().contains("Studio A"));
    let c = edit_song(3, 2, json!({"title":"Glass","bpm":120,"notes":"Studio B"}));
    let receipt = apply(&mut h, &c)?;
    let after = h.projection("brunch", "set")?;
    for f in ["active", "published", "show_seq"] {
        assert_eq!(before[f], after[f]);
    }
    drop(h);
    let mut h = fixtures(&tmp.0)?;
    assert_eq!(send(&mut h, &c)?, receipt);
    assert_eq!(h.projection("brunch", "set")?, after);
    assert_eq!(h.replay("brunch", "set", i64::MAX)?["state"], after);
    apply(
        &mut h,
        &cmd("UndoDraft", json!({"operation":c.operation_id}), 4),
    )?;
    before["charts"]["glass"]["revision"] = json!(4);
    before["rows"][1]["chart"]["revision"] = json!(4);
    before["rows"][1]["pin"] = json!(hash(&before["charts"]["glass"]));
    assert_eq!(h.projection("brunch", "set")?, before);
    assert_eq!(h.replay("brunch", "set", i64::MAX)?["state"], before);
    Ok(())
}

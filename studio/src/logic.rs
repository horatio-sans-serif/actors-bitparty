//! A typed numeric handler shared by both fixture roots.
//! Only data is editable. No source text, callbacks or external effects.
use crate::actor::Command;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
type Check<T> = Result<T, &'static str>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
enum Kind {
    Input,
    Double,
    Increment,
    Validate,
    Return,
}
#[derive(Default, Clone, Serialize, Deserialize)]
struct Network {
    nodes: BTreeMap<String, Kind>,
    edges: BTreeMap<String, String>,
}
#[derive(Default, Serialize, Deserialize)]
struct Builder {
    draft: Network,
    undo: Vec<Network>,
    published: Option<Network>,
    revision: i64,
    result: Option<i64>,
}
#[derive(Deserialize)]
#[serde(tag = "action", content = "payload", deny_unknown_fields)]
enum Edit {
    AddActor { kind: Kind },
    Connect { source: String, target: String },
    RemoveActor { id: String },
    Undo {},
    PublishHandler {},
    RunHandler { input: i64 },
    TestHandler { input: i64 },
}
impl Network {
    fn validate(&self) -> Check<()> {
        let mut seen = BTreeSet::new();
        for (src, dest) in &self.edges {
            if self.nodes.get(src).is_none_or(|k| *k == Kind::Return)
                || self.nodes.get(dest).is_none_or(|k| *k == Kind::Input)
                || !seen.insert(dest)
            {
                return Err("PortMismatch");
            }
            let mut visited = BTreeSet::new();
            let mut node = src;
            while let Some(next) = self.edges.get(node) {
                if !visited.insert(node) {
                    return Err("WaitCycle");
                }
                node = next;
            }
        }
        Ok(())
    }
    fn compile(&self) -> Check<Vec<&Kind>> {
        self.validate()?;
        let mut id = self
            .nodes
            .iter()
            .find(|(_, k)| **k == Kind::Input)
            .map(|(id, _)| id)
            .ok_or("MissingInput")?;
        let mut code = Vec::new();
        loop {
            let kind = &self.nodes[id];
            code.push(kind);
            if *kind == Kind::Return {
                break;
            }
            id = self.edges.get(id).ok_or("UnconnectedPort")?;
        }
        if code.len() != self.nodes.len() {
            return Err("UnreachableNode");
        }
        Ok(code)
    }
    fn run(&self, mut v: i64) -> Check<i64> {
        for op in self.compile()? {
            v = match op {
                Kind::Input | Kind::Return => v,
                Kind::Double => v.checked_mul(2).ok_or("Overflow")?,
                Kind::Increment => v.checked_add(1).ok_or("Overflow")?,
                Kind::Validate if !(0..=100).contains(&v) => return Err("OutOfRange"),
                Kind::Validate => v,
            }
        }
        Ok(v)
    }
}
pub fn initial() -> Value {
    json!(Builder::default())
}
pub fn reduce(state: &Value, c: &Command, _: Option<&crate::actor::Previous>) -> Check<Value> {
    let mut b: Builder = serde_json::from_value(state.clone()).map_err(|_| "InvalidSnapshot")?;
    let edit: Edit = serde_json::from_value(json!({"action":c.action,"payload":c.payload}))
        .map_err(|_| "BadSchema")?;
    let before = b.draft.clone();
    let changes = matches!(
        edit,
        Edit::AddActor { .. } | Edit::Connect { .. } | Edit::RemoveActor { .. }
    );
    match edit {
        Edit::AddActor { kind } => {
            if b.draft.nodes.len() >= 64 {
                return Err("QueueFull");
            }
            b.draft.nodes.insert(c.operation_id.to_string(), kind);
        }
        Edit::Connect { source, target } => {
            if b.draft.edges.contains_key(&source) {
                return Err("PortOccupied");
            }
            b.draft.edges.insert(source, target);
            b.draft.validate()?;
        }
        Edit::RemoveActor { id } => {
            b.draft.nodes.remove(&id).ok_or("NoRoute")?;
            b.draft.edges.retain(|s, t| s != &id && t != &id);
        }
        Edit::Undo {} => b.draft = b.undo.pop().ok_or("NoHistory")?,
        Edit::PublishHandler {} => {
            b.draft.compile()?;
            b.published = Some(b.draft.clone());
            b.revision += 1;
        }
        Edit::RunHandler { input } => {
            b.result = Some(b.published.as_ref().ok_or("NotPublished")?.run(input)?)
        }
        Edit::TestHandler { input } => b.result = Some(b.draft.run(input)?),
    }
    if changes {
        if b.undo.len() >= 16 {
            b.undo.remove(0);
        }
        b.undo.push(before);
    }
    Ok(json!(b))
}

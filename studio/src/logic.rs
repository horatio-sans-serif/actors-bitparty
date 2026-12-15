//! Pure handlers shared by all fixture roots. The program contains data, never callbacks.
use crate::{actor::Command, host::hash};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
type Check<T> = Result<T, &'static str>;

const LIMIT: usize = 64;
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
enum Kind {
    Input,
    Double,
    Increment,
    Validate,
    Compare,
    Branch,
    Join,
    Return,
}
#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
enum Port {
    #[default]
    Value,
    Condition,
    Yes,
    No,
}
impl Kind {
    // This is also the explicit dependency order. The predicate is a boolean.
    // Yes and No carry mutually exclusive numbers, never two eager computations.
    fn inputs(self) -> &'static [Port] {
        match self {
            Self::Input => &[],
            Self::Join => &[Port::Yes, Port::No],
            Self::Branch => &[Port::Value, Port::Condition],
            _ => &[Port::Value],
        }
    }
    fn outputs(self) -> &'static [Port] {
        match self {
            Self::Return => &[],
            Self::Branch => &[Port::Yes, Port::No],
            Self::Compare => &[Port::Value, Port::Condition],
            _ => &[Port::Value],
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
struct Wire {
    source: String,
    #[serde(default)]
    output: Port,
    target: String,
    #[serde(default)]
    input: Port,
}
#[derive(Default, Clone, Serialize, Deserialize)]
struct Network {
    nodes: BTreeMap<String, Kind>,
    // Retain the original encoding for plain numerical edges. Old journal
    // entries must reproduce their precise state digest after an upgrade.
    edges: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    links: BTreeSet<Wire>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    thresholds: BTreeMap<String, i64>,
}
#[derive(Default, Serialize, Deserialize)]
struct Builder {
    draft: Network,
    undo: Vec<Network>,
    published: Option<Network>,
    revision: i64,
    result: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    program: Option<Vec<Instruction>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    execution: Option<Execution>,
}
#[derive(Deserialize)]
#[serde(tag = "action", content = "payload", deny_unknown_fields)]
enum Edit {
    AddActor {
        kind: Kind,
    },
    Connect(Wire),
    Disconnect {
        source: String,
        output: Port,
    },
    SetThreshold {
        id: String,
        value: i64,
    },
    RemoveActor {
        id: String,
    },
    Undo {},
    PublishHandler {
        #[serde(default)]
        mapped: bool,
    },
    RunHandler {
        input: i64,
    },
    TestHandler {
        input: i64,
        #[serde(default)]
        mapped: bool,
    },
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct Instruction {
    id: String,
    kind: Kind,
    inputs: Vec<Wire>,
    #[serde(skip_serializing_if = "Option::is_none")]
    threshold: Option<i64>,
}
#[derive(Serialize, Deserialize)]
struct Visit {
    id: String,
    value: i64,
    arm: Option<Port>,
}
#[derive(Serialize, Deserialize)]
struct Execution {
    graph: String,
    input: i64,
    path: Vec<Visit>,
}
#[derive(Serialize)]
struct Fault {
    id: String,
    code: &'static str,
}
type Inputs = BTreeMap<(String, Port), Wire>;

fn visit(
    id: &str,
    net: &Network,
    inputs: &Inputs,
    seen: &mut BTreeSet<String>,
    open: &mut BTreeSet<String>,
    order: &mut Vec<String>,
) -> Check<()> {
    if seen.contains(id) {
        return Ok(());
    }
    if !open.insert(id.to_owned()) {
        return Err("WaitCycle");
    }
    for &pin in net.nodes[id].inputs() {
        if let Some(wire) = inputs.get(&(id.to_owned(), pin)) {
            visit(&wire.source, net, inputs, seen, open, order)?;
        }
    }
    open.remove(id);
    seen.insert(id.to_owned());
    order.push(id.to_owned());
    Ok(())
}

impl Network {
    fn wires(&self) -> impl Iterator<Item = Wire> + '_ {
        self.edges
            .iter()
            .map(|(source, target)| Wire {
                source: source.clone(),
                target: target.clone(),
                output: Port::Value,
                input: Port::Value,
            })
            .chain(self.links.iter().cloned())
    }
    fn validate(&self) -> Check<Inputs> {
        if self.nodes.len() > LIMIT || self.links.len() + self.edges.len() > 2 * LIMIT {
            return Err("QueueFull");
        }
        let mut inputs = Inputs::new();
        let mut outputs = BTreeSet::new();
        for wire in self.wires() {
            let src = self.nodes.get(&wire.source).ok_or("PortMismatch")?;
            let dst = self.nodes.get(&wire.target).ok_or("PortMismatch")?;
            if !src.outputs().contains(&wire.output)
                || !dst.inputs().contains(&wire.input)
                || (wire.output == Port::Condition) != (wire.input == Port::Condition)
            {
                return Err("PortMismatch");
            }
            if !outputs.insert((wire.source.clone(), wire.output))
                || inputs
                    .insert((wire.target.clone(), wire.input), wire)
                    .is_some()
            {
                return Err("PortOccupied");
            }
        }
        // Partial drafts may have open pins. They may never contain cycles,
        // even on a disconnected piece or a path that would not run.
        let (mut seen, mut open, mut order) = Default::default();
        for node in self.nodes.keys() {
            visit(node, self, &inputs, &mut seen, &mut open, &mut order)?;
        }
        Ok(inputs)
    }
    fn compile(&self) -> Check<Vec<Instruction>> {
        let inputs = self.validate()?;
        let single = |kind, missing| {
            let mut nodes = self.nodes.iter().filter(|(_, k)| **k == kind);
            let (id, _) = nodes.next().ok_or(missing)?;
            if nodes.next().is_some() {
                return Err("UnreachableNode");
            }
            Ok(id)
        };
        single(Kind::Input, "MissingInput")?;
        let end = single(Kind::Return, "MissingReturn")?;
        let mut order = Vec::new();
        visit(
            end,
            self,
            &inputs,
            &mut BTreeSet::new(),
            &mut BTreeSet::new(),
            &mut order,
        )?;
        let mut program = Vec::new();
        // Prove static path compatibility, including nested joins. The stack
        // records open branch IDs and the exact arm supplying each input.
        type Guard = Vec<(String, Port)>;
        let mut guards: BTreeMap<(String, Port), Guard> = BTreeMap::new();
        for id in order {
            let kind = self.nodes[&id];
            let wires = kind
                .inputs()
                .iter()
                .map(|pin| {
                    inputs
                        .get(&(id.clone(), *pin))
                        .cloned()
                        .ok_or("UnconnectedPort")
                })
                .collect::<Check<Vec<_>>>()?;
            let guard = |wire: &Wire| {
                guards
                    .get(&(wire.source.clone(), wire.output))
                    .cloned()
                    .ok_or("UnconnectedPort")
            };
            let mut path = wires.first().map(guard).transpose()?.unwrap_or_default();
            if kind == Kind::Join {
                let mut other = guard(&wires[1])?;
                match (path.pop(), other.pop()) {
                    (Some((yes, Port::Yes)), Some((no, Port::No)))
                        if yes == no && path == other =>
                    {
                        ()
                    }
                    _ => return Err("JoinOrder"),
                }
            }
            if kind == Kind::Branch && path != guard(&wires[1])? {
                return Err("GuardMismatch");
            }
            if kind == Kind::Return && !path.is_empty() {
                return Err("OpenBranch");
            }
            for &port in kind.outputs() {
                let mut next = path.clone();
                if kind == Kind::Branch {
                    next.push((id.clone(), port));
                }
                guards.insert((id.clone(), port), next);
            }
            let threshold =
                (kind == Kind::Compare).then(|| self.thresholds.get(&id).copied().unwrap_or(10));
            program.push(Instruction {
                id,
                kind,
                inputs: wires,
                threshold,
            });
        }
        if program.len() != self.nodes.len() {
            return Err("UnreachableNode");
        }
        if guards.len() != inputs.len() {
            return Err("UnconnectedPort");
        }
        Ok(program)
    }
    fn connect(&mut self, w: Wire) -> Check<()> {
        if self
            .wires()
            .any(|x| x.source == w.source && x.output == w.output)
        {
            return Err("PortOccupied");
        }
        if w.input == Port::Value && w.output == Port::Value {
            self.edges.insert(w.source, w.target);
        } else {
            self.links.insert(w);
        }
        self.validate()?;
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Token {
    Number(i64),
    Condition(bool),
}
fn execute(program: &[Instruction], input: i64) -> Result<(i64, Execution), Fault> {
    let mut path = Vec::new();
    let mut values = BTreeMap::new();
    for step in program {
        let get = |i: usize| {
            let wire = &step.inputs[i];
            values.get(&(wire.source.clone(), wire.output)).copied()
        };
        let fail = |code| Fault {
            id: step.id.clone(),
            code,
        };
        let mut arm = None;
        let mut value = match step.kind {
            Kind::Input => input,
            Kind::Join => match (get(0), get(1)) {
                (Some(Token::Number(n)), None) => {
                    arm = Some(Port::Yes);
                    n
                }
                (None, Some(Token::Number(n))) => {
                    arm = Some(Port::No);
                    n
                }
                (None, None) => continue,
                _ => return Err(fail("JoinOrder")),
            },
            _ => match get(0) {
                Some(Token::Number(n)) => n,
                None => continue,
                _ => return Err(fail("PortMismatch")),
            },
        };
        let mut out = Port::Value;
        match step.kind {
            Kind::Compare => {
                let yes = value >= step.threshold.ok_or_else(|| fail("InvalidSnapshot"))?;
                values.insert((step.id.clone(), Port::Condition), Token::Condition(yes));
            }
            Kind::Branch => {
                let Some(Token::Condition(yes)) = get(1) else {
                    return Err(fail("GuardMismatch"));
                };
                out = if yes { Port::Yes } else { Port::No };
                arm = Some(out);
            }
            Kind::Double => value = value.checked_mul(2).ok_or_else(|| fail("Overflow"))?,
            Kind::Increment => value = value.checked_add(1).ok_or_else(|| fail("Overflow"))?,
            Kind::Validate if !(0..=100).contains(&value) => return Err(fail("OutOfRange")),
            _ => (),
        }
        path.push(Visit {
            id: step.id.clone(),
            value,
            arm,
        });
        if step.kind == Kind::Return {
            return Ok((
                value,
                Execution {
                    graph: hash(&json!(program)),
                    input,
                    path,
                },
            ));
        }
        values.insert((step.id.clone(), out), Token::Number(value));
    }
    Err(Fault {
        id: String::new(),
        code: "MissingReturn",
    })
}
pub fn initial() -> Value {
    json!(Builder::default())
}

// For a rejected preview only. Never add source data to an authorization
// failure. Reuse the pure, bounded executor on the same validated snapshot.
pub fn fault(state: &Value, c: &Command, code: &str) -> Option<Value> {
    if !matches!(code, "OutOfRange" | "Overflow") {
        return None;
    }
    let b: Builder = serde_json::from_value(state.clone()).ok()?;
    let net = match c.action.as_str() {
        "TestHandler" => &b.draft,
        "RunHandler" => b.published.as_ref()?,
        _ => return None,
    };
    let err = execute(&net.compile().ok()?, c.payload["input"].as_i64()?).err()?;
    (err.code == code).then(|| json!(err))
}
pub fn reduce(state: &Value, c: &Command, _: Option<&crate::actor::Previous>) -> Check<Value> {
    let mut b: Builder = serde_json::from_value(state.clone()).map_err(|_| "InvalidSnapshot")?;
    let edit: Edit = serde_json::from_value(json!({"action":c.action,"payload":c.payload}))
        .map_err(|_| "BadSchema")?;
    let before = b.draft.clone();
    let changes = matches!(
        edit,
        Edit::AddActor { .. }
            | Edit::Connect(_)
            | Edit::Disconnect { .. }
            | Edit::RemoveActor { .. }
            | Edit::SetThreshold { .. }
    );
    match edit {
        Edit::AddActor { kind } => {
            if b.draft.nodes.len() >= LIMIT {
                return Err("QueueFull");
            }
            if b.draft
                .nodes
                .insert(c.operation_id.to_string(), kind)
                .is_some()
            {
                return Err("OperationConflict");
            }
        }
        Edit::Connect(w) => b.draft.connect(w)?,
        Edit::Disconnect { source, output } => {
            let n = b.draft.links.len();
            b.draft
                .links
                .retain(|w| w.source != source || w.output != output);
            if n == b.draft.links.len()
                && (output != Port::Value || b.draft.edges.remove(&source).is_none())
            {
                return Err("NoRoute");
            }
        }
        Edit::SetThreshold { id, value } => {
            if b.draft.nodes.get(&id) != Some(&Kind::Compare) {
                return Err("PortMismatch");
            }
            if i32::try_from(value).is_err() {
                return Err("BadSchema");
            }
            b.draft.thresholds.insert(id, value);
        }
        Edit::RemoveActor { id } => {
            b.draft.nodes.remove(&id).ok_or("NoRoute")?;
            b.draft.edges.retain(|s, t| s != &id && t != &id);
            b.draft.links.retain(|w| w.source != id && w.target != id);
            b.draft.thresholds.remove(&id);
        }
        Edit::Undo {} => b.draft = b.undo.pop().ok_or("NoHistory")?,
        Edit::PublishHandler { mapped } => {
            let code = b.draft.compile()?;
            if mapped || b.program.is_some() || !b.draft.links.is_empty() {
                b.result = None;
                b.execution = None;
            }
            b.program = (mapped || !b.draft.links.is_empty()).then_some(code);
            b.published = Some(b.draft.clone());
            b.revision = b.revision.checked_add(1).ok_or("Overflow")?;
        }
        Edit::TestHandler { input, .. } | Edit::RunHandler { input } => {
            let test = matches!(edit, Edit::TestHandler { .. });
            let net = if test {
                &b.draft
            } else {
                b.published.as_ref().ok_or("NotPublished")?
            };
            let code = net.compile()?;
            let mapped = !net.links.is_empty()
                || if test {
                    matches!(edit, Edit::TestHandler { mapped: true, .. })
                } else {
                    b.program.is_some()
                };
            if !test && b.program.as_ref() != mapped.then_some(&code) {
                return Err("InvalidSnapshot");
            }
            let (value, execution) = execute(&code, input).map_err(|e| e.code)?;
            b.result = Some(value);
            b.execution = mapped.then_some(execution);
        }
    }
    if changes {
        if b.undo.len() >= 16 {
            b.undo.remove(0);
        }
        b.undo.push(before);
    }
    Ok(json!(b))
}

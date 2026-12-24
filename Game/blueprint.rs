pub use crate::inventory::*;

pub mod work {
    use crate::error::{Error, Res};
    use crate::inventory::*;
    pub use crate::material_work::work::*;
    use std::collections::{BTreeMap, BTreeSet};

    /// Portable instructions use local coordinates and previous step numbers.
    /// Only an active job has world identities.
    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
    #[repr(u8)]
    pub enum Op { #[default] Strike, Split, Scrape, Grind, Bend, Twist, Bind, Unbind, Place, Hinge, String, Weave, Guide, Basket, Include }
    impl Op {
        pub const COUNT: usize = 15;
        pub const ALL: [Op; Op::COUNT] = [Op::Strike, Op::Split, Op::Scrape, Op::Grind, Op::Bend, Op::Twist, Op::Bind, Op::Unbind, Op::Place,
            Op::Hinge, Op::String, Op::Weave, Op::Guide, Op::Basket, Op::Include];
        pub fn from_index(i: u32) -> Option<Op> { Self::ALL.get(i as usize).copied() }
    }
    pub const VERBS: [&str; Op::COUNT] = ["Strike", "Split", "Scrape", "Grind", "Bend", "Twist", "Bind", "Unbind", "Place", "Hinge", "String", "Weave",
        "Guide", "Weave basket", "Include"];
    pub fn verb(op: Op) -> &'static str { VERBS[op as usize] }

    #[derive(Clone, Copy, PartialEq, Debug)]
    pub struct Role {
        pub kind: Item,
        pub length: f32, pub diameter: f32, pub tolerance: f32,
        pub sharp: bool,
        /// An earlier step whose result is used, or -1.
        pub from: i32,
        /// Zero accepts any substance, like a model from a sketch.
        pub substance: i32,
    }
    impl Default for Role {
        fn default() -> Self { Role { kind: Item::Stone, length: 0., diameter: 0., tolerance: 0.35, sharp: false, from: -1, substance: 0 } }
    }
    impl Role {
        pub fn of(kind: Item) -> Role { Role { kind, ..Default::default() } }
        pub fn matches(a: &Artifact) -> i32 { if a.item == Item::Stone { 1 + cells::kind(a) as i32 } else { 0 } }
        pub fn fits(&self, a: &Artifact) -> bool {
            let within = |want: f32, have: f32| want == 0. || (want - have).abs() <= want * self.tolerance + 0.0001;
            (self.kind == a.item || (matches!(self.kind, Item::Stick | Item::Log) && material(a).kind == Substance::Wood))
                && (self.substance == 0 || self.substance == Role::matches(a))
                && within(self.length, a.length) && within(self.diameter, a.diameter) && (!self.sharp || measure(a).sharp())
        }
        pub fn observed(a: &Artifact) -> Role {
            Role { kind: a.item, length: a.length, diameter: a.diameter, tolerance: 0.45, substance: Role::matches(a), ..Default::default() }
        }
        fn valid(&self, i: i32) -> bool {
            valid_item(self.kind) && (0. ..=30.).contains(&self.length) && (0. ..=5.).contains(&self.diameter) && (0. ..=2.).contains(&self.tolerance)
                && (0..=Substance::Mixed as i32 + 1).contains(&self.substance) && (-1..i).contains(&self.from)
        }
    }
    #[derive(Clone, PartialEq, Debug)]
    pub struct Step {
        pub op: Op,
        pub target: Role, pub tool: Role,
        pub at: V3, pub angles: V3, pub grip: V3,
        pub effort: f32, pub goal: f32,
        pub side: i32,
        pub include: String,
        pub strands: i32,
    }
    impl Default for Step {
        fn default() -> Self {
            Step { op: Op::Strike, target: Role::default(), tool: Role::default(), at: V3::ZERO, angles: V3::ZERO, grip: V3::ZERO,
                effort: 10., goal: 0., side: 0, include: String::new(), strands: 6 }
        }
    }
    impl Step {
        pub fn needs_tool(&self) -> bool { matches!(self.op, Op::Strike | Op::Split | Op::Scrape | Op::Grind | Op::Bind | Op::Twist | Op::String | Op::Weave) }
        pub fn placed(&self) -> bool { matches!(self.op, Op::Place | Op::Hinge) }
        /// Whether this can be step number `i` of a design.
        pub fn valid(&self, i: i32) -> bool {
            (2..=40).contains(&self.strands) && self.target.valid(i) && self.tool.valid(i)
                && [self.at, self.angles, self.grip].iter().all(|&v| vabs(v).le(V3::splat(100.)).all())
                && self.effort > 0. && self.effort <= 50. && (0. ..=10.).contains(&self.goal) && matches!(self.side, 0 | 1)
                && (self.op == Op::Include) != self.include.is_empty() && (self.op != Op::Guide || recipe_for(self.target.kind).is_some())
        }
    }
    #[derive(Clone, PartialEq, Debug)]
    pub struct Design {
        pub id: String, pub name: String, pub description: String, pub author: String, pub collection: String, pub parent: String,
        pub revision: i32,
        pub steps: Vec<Step>,
    }
    impl Default for Design {
        fn default() -> Self {
            Design { id: String::new(), name: String::new(), description: String::new(), author: String::new(), collection: String::new(),
                parent: String::new(), revision: 1, steps: vec![] }
        }
    }
    impl Design {
        pub fn key(&self) -> String { format!("{}@{}", self.id, self.revision) }
        fn valid(&self) -> bool {
            (1..=80).contains(&self.id.len()) && (1..=160).contains(&self.name.len()) && self.description.len() <= 2048
                && [&self.collection, &self.author, &self.parent].iter().all(|s| s.len() <= 160)
                && (1..=1000000).contains(&self.revision) && (1..=512).contains(&self.steps.len())
        }
    }
    pub fn require(ok: bool) -> Res { if ok { Ok(()) } else { Err(Error::new("Invalid or incompatible recipe book")) } }

    #[derive(Clone, PartialEq, Debug, Default)]
    pub struct Book { pub entries: BTreeMap<String, Design> }
    impl Book {
        /// Expand on demand. Subplans cannot refer to a caller's work or skip
        /// ahead. Their last result becomes the output of the inclusion.
        /// `closure` collects every design used.
        fn expand(&self, key: &str, out: &mut Vec<Step>, stack: &mut Vec<String>, closure: &mut BTreeSet<String>) -> Res {
            let design = self.entries.get(key).filter(|d| d.valid() && d.key() == key);
            require(stack.len() < 24 && !stack.iter().any(|k| k == key))?;
            let Some(design) = design else { return require(false) };
            stack.push(key.into());
            closure.insert(key.into());
            let mut links: Vec<i32> = vec![];
            for s in &design.steps {
                require(out.len() < 1024 && s.valid(links.len() as i32))?;
                if s.op == Op::Include { self.expand(&s.include, out, stack, closure)?; } else {
                    let mut s = s.clone();
                    for from in [&mut s.target.from, &mut s.tool.from] { if *from >= 0 { *from = links[*from as usize]; } }
                    out.push(s);
                }
                links.push(out.len() as i32 - 1);
            }
            stack.pop();
            Ok(())
        }
        pub fn plan(&self, key: &str) -> Res<Vec<Step>> {
            let mut steps = vec![];
            self.expand(key, &mut steps, &mut vec![], &mut BTreeSet::new())?;
            Ok(steps)
        }
        pub fn validate(&self) -> Res {
            require(self.entries.len() <= 2048)?;
            let mut total = 0;
            for key in self.entries.keys() { total += self.plan(key)?.len(); require(total <= 65536)?; }
            Ok(())
        }
        /// These designs and all that they include.
        pub fn subset(&self, keys: &BTreeSet<String>) -> Res<Book> {
            let mut ids = BTreeSet::new();
            for key in keys { self.expand(key, &mut vec![], &mut vec![], &mut ids)?; }
            Ok(Book { entries: self.entries.iter().filter(|(k, _)| ids.contains(*k)).map(|(k, d)| (k.clone(), d.clone())).collect() })
        }
    }
    pub fn starters() -> Book {
        let mut b = Book::default();
        let mut add = |id: &str, name: &str, steps: Vec<Step>| {
            let description = format!("{}{}{}", steps.len(), if steps.len() == 1 { " step / " } else { " steps / " }, verb(steps[0].op));
            let d = Design { id: format!("field.{id}"), name: name.into(), description, author: "Hewn".into(), collection: "Field guides".into(), steps, ..Default::default() };
            b.entries.insert(d.key(), d);
        };
        let step = |op, target, tool| Step { op, target: Role::of(target), tool: Role::of(tool), ..Default::default() };
        for r in &RECIPES {
            let s = match r.item {
                Item::Stone => Step { at: X * 0.19, effort: 24., ..step(Op::Strike, Item::Stone, Item::Stone) },
                Item::Cord => step(Op::Twist, Item::Fibre, Item::Fibre),
                Item::Bow => step(Op::String, Item::Stick, Item::Stick),
                item => step(Op::Guide, item, Item::Fibre),
            };
            add(item_name(r.item), if r.item == Item::Stone { "Knap stone" } else { item_name(r.item) }, vec![s]);
        }
        add("screen", "Woven screen", vec![Step { at: X * 0.32, ..step(Op::Weave, Item::Stick, Item::Stick) }]);
        add("basket", "Woven basket", vec![step(Op::Basket, Item::Stick, Item::Stone)]);
        add("stake", "Sharpened stake", (0..12).map(|k| {
            let mut s = Step { effort: 18., angles: v3(0., -k as f32 * PI * 0.5, 0.23), ..step(Op::Scrape, Item::Stick, Item::Stone) };
            s.tool.sharp = true;
            s.target.from = k - 1;
            s
        }).collect());
        add("hatchet", "Bind a stone to a handle", vec![Step { at: v3(0.02, 0.27, 0.), angles: Z * (-PI * 0.5), grip: -Y * 0.19, ..step(Op::Bind, Item::Stick, Item::Stone) }]);
        add("frame", "A-frame shelter", (0..12).map(|k| {
            let side = if k % 2 == 1 { 1f32 } else { -1. };
            let mut s = Step { at: v3(side * 0.52, 1.25, (k as f32 - 5.5) * 0.063), angles: Z * (side * 0.62), side: 1, ..step(Op::Place, Item::Log, Item::Stone) };
            s.target.length = 3.;
            s
        }).collect());
        b
    }

    #[derive(Clone, PartialEq, Debug, Default)]
    pub struct Job { pub steps: Vec<Step>, pub done: Vec<u64>, pub target: u64, pub tool: u64, pub site: V3, pub anchored: bool }
    impl Job {
        pub fn active(&self) -> bool { self.done.len() < self.steps.len() }
        pub fn start(&mut self, steps: Vec<Step>) { *self = Job { steps, ..Default::default() }; }
        /// The object for a role. `pinned` insists on one and `except` rules
        /// one out. Zero is neither.
        pub fn choose(&self, bag: &Inventory, role: &Role, mut pinned: u64, except: u64) -> Option<ArtifactRef> {
            if role.from >= 0 { pinned = *self.done.get(role.from as usize).filter(|&&id| id != 0)?; }
            let fits = |a: &ArtifactRef| a.id != except && role.fits(a);
            if pinned != 0 { return bag.find_id(pinned).filter(fits); }
            bag.hauled().filter(fits).or_else(|| bag.stock().iter().find(|a| fits(a)).cloned())
        }
        /// The same, or else the smallest piece of wood that can be cut to fit.
        pub fn supply(&self, bag: &Inventory, role: &Role, mut pinned: u64, except: u64) -> Option<ArtifactRef> {
            let whole = self.choose(bag, role, pinned, except);
            if whole.is_some() || !matches!(role.kind, Item::Stick | Item::Log) { return whole; }
            if role.from >= 0 { pinned = *self.done.get(role.from as usize)?; }
            let purpose = crate::cutting::Purpose::Role(*role);
            bag.hauled().iter().chain(bag.stock()).filter(|a| a.id != except && (pinned == 0 || a.id == pinned) && crate::cutting::serves(bag, a, &purpose))
                .min_by_key(|a| a.milligrams()).cloned()
        }
    }
    #[derive(Clone, PartialEq, Debug, Default)]
    pub struct Record { pub step: Step, pub a: u64, pub b: u64, pub out: u64, pub supplies: Vec<u64> }
    #[derive(Clone, PartialEq, Debug, Default)]
    pub struct Notebook { pub job: Job, pub history: Vec<Record> }
    impl Notebook {
        pub fn log(&mut self, r: Record) {
            if self.history.len() == 512 { self.history.remove(0); }
            self.history.push(r);
        }
        /// The steps which made the objects in `need`. `prior` gets the step
        /// number of each intermediate result.
        pub fn trace(&self, mut need: BTreeSet<u64>, prior: &mut BTreeMap<u64, i32>) -> Vec<Step> {
            let mut used = vec![];
            for r in self.history.iter().rev() {
                if r.step.placed() || !need.remove(&r.out) { continue; }
                need.extend([r.a, r.b].into_iter().filter(|&id| id != 0).chain(r.supplies.iter().copied()));
                used.push(r);
            }
            let mut plan: Vec<Step> = vec![];
            for r in used.into_iter().rev() {
                let mut s = r.step.clone();
                s.target.from = prior.get(&r.a).copied().unwrap_or(-1);
                s.tool.from = prior.get(&r.b).copied().unwrap_or(-1);
                prior.insert(r.out, plan.len() as i32);
                plan.push(s);
            }
            plan
        }
        pub fn learn(&self, result: u64) -> Vec<Step> { self.trace(BTreeSet::from([result]), &mut BTreeMap::new()) }
    }
}

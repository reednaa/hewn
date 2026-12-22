pub use crate::blueprint::*;
/// Portable recipe books as JSON.
pub mod files {
    use super::*;
    pub use crate::blueprint::work::*;
    use crate::error::{Error, Res};
    use serde_json::{Map, Value, json};
    use std::{collections::BTreeMap, path::Path};
    pub const FILE_LIMIT: usize = 8 * 1024 * 1024;

    fn invalid() -> Error { Error::new("Invalid or incompatible recipe book") }
    fn require(ok: bool) -> Res { if ok { Ok(()) } else { Err(invalid()) } }
    /// An object of the document with typed access to its members.
    struct Row<'a>(&'a Map<String, Value>);
    impl<'a> Row<'a> {
        fn of(v: &'a Value) -> Res<Row<'a>> { v.as_object().map(Row).ok_or_else(invalid) }
        fn get(&self, key: &str) -> Res<&'a Value> { self.0.get(key).ok_or_else(invalid) }
        fn row(&self, key: &str) -> Res<Row<'a>> { Row::of(self.get(key)?) }
        fn text(&self, key: &str, limit: usize) -> Res<&'a str> {
            self.get(key)?.as_str().filter(|s| s.len() <= limit && !s.contains('\0')).ok_or_else(invalid)
        }
        fn string(&self, key: &str) -> Res<String> { self.text(key, 160).map(String::from) }
        fn number(&self, key: &str) -> Res<f32> { number(self.get(key)?).map(|x| x as f32) }
        fn integer(&self, key: &str) -> Res<i32> {
            let x = number(self.get(key)?)?;
            require(x == x.floor())?;
            Ok(x as i32)
        }
        /// Files from before the member existed keep its default.
        fn optional(&self, key: &str, default: i32) -> Res<i32> { if self.0.contains_key(key) { self.integer(key) } else { Ok(default) } }
        fn list(&self, key: &str, limit: usize) -> Res<&'a Vec<Value>> { self.get(key)?.as_array().filter(|a| a.len() <= limit).ok_or_else(invalid) }
        fn vector(&self, key: &str) -> Res<V3> {
            let [x, y, z] = &self.list(key, 3)?[..] else { return Err(invalid()) };
            Ok(v3(number(x)? as f32, number(y)? as f32, number(z)? as f32))
        }
        fn role(&self, key: &str) -> Res<Role> {
            let d = self.row(key)?;
            let name = d.text("kind", 160)?;
            let kind = Item::ALL.into_iter().find(|&i| item_name(i) == name).ok_or_else(invalid)?;
            let sharp = d.integer("sharp")?;
            require(sharp == 0 || sharp == 1)?;
            Ok(Role { kind, length: d.number("length")?, diameter: d.number("diameter")?, tolerance: d.number("tolerance")?,
                sharp: sharp == 1, from: d.integer("from")?, substance: d.optional("material", 0)? })
        }
        fn step(&self) -> Res<Step> {
            let op = self.text("op", 160)?;
            let op = Op::ALL.into_iter().find(|&o| verb(o) == op).ok_or_else(invalid)?;
            Ok(Step { op, target: self.role("target")?, tool: self.role("tool")?, at: self.vector("at")?, angles: self.vector("angles")?,
                grip: self.vector("grip")?, effort: self.number("joules")?, goal: self.number("goal")?, side: self.integer("side")?,
                include: self.string("include")?, strands: self.optional("strands", Step::default().strands)? })
        }
        fn design(&self) -> Res<Design> {
            Ok(Design { id: self.text("id", 80)?.into(), revision: self.integer("revision")?, name: self.string("name")?,
                description: self.text("description", 2048)?.into(), collection: self.string("collection")?, author: self.string("author")?,
                parent: self.string("parent")?, steps: self.list("steps", 512)?.iter().map(|s| Row::of(s)?.step()).collect::<Res<_>>()? })
        }
    }
    fn number(n: &Value) -> Res<f64> { n.as_f64().filter(|x| x.abs() <= 1000000.).ok_or_else(invalid) }
    fn role(r: &Role) -> Value {
        json!({"kind": item_name(r.kind), "length": r.length, "diameter": r.diameter, "tolerance": r.tolerance, "sharp": r.sharp as i32, "from": r.from, "material": r.substance})
    }
    fn document(d: &Design) -> Value {
        // Adding zero removes the sign of a negative zero.
        let vec = |p: V3| json!([p.x + 0., p.y + 0., p.z + 0.]);
        let steps: Vec<_> = d.steps.iter().map(|s| json!({"op": verb(s.op), "target": role(&s.target), "tool": role(&s.tool),
            "at": vec(s.at), "angles": vec(s.angles), "grip": vec(s.grip), "joules": s.effort, "strands": s.strands,
            "goal": s.goal, "side": s.side, "include": s.include})).collect();
        json!({"id": d.id, "revision": d.revision, "name": d.name, "description": d.description, "author": d.author,
            "collection": d.collection, "parent": d.parent, "steps": steps})
    }
    pub fn encode(b: &Book) -> Res<Vec<u8>> {
        b.validate()?;
        let recipes: Vec<_> = b.entries.values().map(document).collect();
        let data = json!({"format": "hewnrecipes", "version": 2, "recipes": recipes}).to_string().into_bytes();
        require(data.len() <= FILE_LIMIT)?;
        Ok(data)
    }
    pub fn decode(data: &[u8]) -> Res<Book> {
        require(!data.is_empty() && data.len() <= FILE_LIMIT)?;
        let root: Value = serde_json::from_slice(data).map_err(|_| invalid())?;
        let root = Row::of(&root)?;
        let format = root.text("format", 160)?;
        require(matches!(format, "hewnrecipes" | "subwrecipes") && matches!(root.integer("version")?, 1 | 2))?;
        let mut b = Book::default();
        for record in root.list("recipes", 2048)? {
            let mut d = Row::of(record)?.design()?;
            // The author participates in conflict detection. Keep old field
            // guides identical to their built-in counterparts during import.
            if format == "subwrecipes" && d.author == "Subw" && (d.id.starts_with("field.") || d.id == "examples.latch") { d.author = "Hewn".into(); }
            require(b.entries.insert(d.key(), d).is_none())?;
        }
        b.validate()?;
        Ok(b)
    }
    pub fn read(path: &Path) -> Res<Book> {
        require(path.metadata().is_ok_and(|m| m.is_file() && m.len() <= FILE_LIMIT as u64))?;
        decode(&std::fs::read(path)?)
    }
    pub fn write(path: &Path, b: &Book) -> Res {
        crate::archive::store(path, &encode(b)?).map_err(|_| Error::new("Could not write recipe book"))
    }
    /// Visit dependencies first. A conflicting child also forks its callers so
    /// every imported plan retains its meaning. A repeated import is idempotent.
    pub fn merged(mut local: Book, incoming: &Book) -> Res<Book> {
        fn add(local: &mut Book, incoming: &Book, mapped: &mut BTreeMap<String, String>, key: &str) -> String {
            if let Some(known) = mapped.get(key) { return known.clone(); }
            let mut d = incoming.entries[key].clone();
            for s in d.steps.iter_mut().filter(|s| s.op == Op::Include) { s.include = add(local, incoming, mapped, &s.include); }
            let conflict = |local: &Book, d: &Design| local.entries.get(&d.key()).is_some_and(|old| old != d);
            if conflict(local, &d) {
                let name = std::mem::take(&mut d.name);
                d.name = if name.len() <= 150 { format!("{name} (variant)") } else { name };
                d.parent = key.into();
                for n in 1.. {
                    d.id = format!("variant-{n}");
                    if !incoming.entries.contains_key(&d.key()) && !conflict(local, &d) { break; }
                }
            }
            let id = d.key();
            local.entries.entry(id.clone()).or_insert(d);
            mapped.insert(key.into(), id.clone());
            id
        }
        incoming.validate()?;
        let mut mapped = BTreeMap::new();
        for key in incoming.entries.keys() { add(&mut local, incoming, &mut mapped, key); }
        local.validate()?;
        Ok(local)
    }
}

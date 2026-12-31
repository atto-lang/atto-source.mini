//! The layer rules of the shared library, seen from an actor-free compiler.
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub struct Unit {
    pub layer: String,
    pub imports: Vec<String>,
    pub domains: BTreeSet<String>,
}
pub type Catalog = BTreeMap<String, Unit>;

fn text<'a>(row: &'a Value, key: &str) -> Result<&'a str, String> {
    row[key]
        .as_str()
        .ok_or_else(|| format!("missing {key}: {row}"))
}
fn texts(row: &Value, key: &str) -> Result<Vec<String>, String> {
    let list = row[key]
        .as_array()
        .ok_or_else(|| format!("missing {key}: {row}"))?;
    list.iter()
        .map(|item| {
            item.as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("bad {key}: {row}"))
        })
        .collect()
}

/// May a unit in `from` import one in `to`? `actor` stands beside `std`: it may
/// use every other layer, and no other layer may use it.
fn may_import(from: &str, to: &str) -> bool {
    let rank = |layer| {
        ["core", "alloc", "std", "actor"]
            .iter()
            .position(|known| *known == layer)
    };
    matches!((rank(from), rank(to)), (Some(from), Some(to)) if to <= from)
}

/// Reads `library-layers-v1.json` and `modules.tsv`, which must agree.
pub fn catalog(layers: &str, modules: &str) -> Result<Catalog, String> {
    let layers: Value = serde_json::from_str(layers).map_err(|error| error.to_string())?;
    let mut tagged = BTreeMap::new();
    let mut lines = modules.lines();
    if lines.next() != Some("path\tlayer\trequires\tdomains") {
        return Err("unexpected modules.tsv header".into());
    }
    for line in lines {
        let [path, layer, _, domains] = line.split('\t').collect::<Vec<_>>()[..] else {
            return Err(format!("bad modules.tsv row: {line}"));
        };
        let domains: BTreeSet<_> = domains.split(',').map(str::to_owned).collect();
        if tagged.insert(path.to_owned(), (layer, domains)).is_some() {
            return Err(format!("duplicate module {path}"));
        }
    }
    let mut units = Catalog::new();
    let rows = layers["sources"].as_array().ok_or("missing sources")?;
    for row in rows {
        let (path, layer) = (text(row, "path")?, text(row, "layer")?);
        let (tag, domains) = tagged
            .remove(path)
            .ok_or_else(|| format!("{path} is not in modules.tsv"))?;
        if tag != layer || !may_import(layer, "core") {
            return Err(format!("{path}: layer {layer}, but modules.tsv says {tag}"));
        }
        if (layer == "actor") != path.starts_with("stdlib/actor/") {
            return Err(format!("{path}: path and layer {layer} disagree"));
        }
        let capabilities = texts(row, "capabilities")?;
        if layer == "core" && capabilities != ["pure"] {
            return Err(format!("{path}: core must be pure"));
        }
        // Some alloc units only compute with sizes and limits; those are pure too.
        if layer == "alloc"
            && capabilities != ["pure"]
            && !capabilities.iter().any(|name| name == "allocator")
        {
            return Err(format!(
                "{path}: alloc must be pure or declare the allocator capability"
            ));
        }
        let unit = Unit {
            layer: layer.to_owned(),
            imports: texts(row, "imports")?,
            domains,
        };
        if units.insert(path.to_owned(), unit).is_some() {
            return Err(format!("duplicate layer entry {path}"));
        }
    }
    if let Some(path) = tagged.keys().next() {
        return Err(format!("{path} has no layer entry"));
    }
    for (path, unit) in &units {
        for import in &unit.imports {
            let target = units
                .get(import)
                .ok_or_else(|| format!("{path} imports unknown {import}"))?;
            if !may_import(&unit.layer, &target.layer) {
                return Err(format!(
                    "{path} ({}) imports {import} ({})",
                    unit.layer, target.layer
                ));
            }
        }
    }
    Ok(units)
}

/// Mini ships general-purpose units outside the actor layer.
fn eligible(unit: &Unit) -> bool {
    unit.layer != "actor" && unit.domains.iter().map(String::as_str).eq(["general"])
}
/// Every unit that Mini may use. Fails when one of them imports a unit that Mini
/// may not use, directly or through other units.
pub fn shipped(units: &Catalog) -> Result<BTreeSet<&str>, String> {
    let shipped: BTreeSet<_> = units
        .iter()
        .filter(|(_, unit)| eligible(unit))
        .map(|(path, _)| path.as_str())
        .collect();
    for path in &shipped {
        // Each import is itself checked here, so one step covers all of them.
        if let Some(import) = units[*path]
            .imports
            .iter()
            .find(|import| !shipped.contains(import.as_str()))
        {
            return Err(format!(
                "Mini ships {path}, which imports {import}, which it does not"
            ));
        }
    }
    Ok(shipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (path, layer, imports, domains)
    type Row<'a> = (&'a str, &'a str, &'a [&'a str], &'a str);
    fn files(rows: &[Row<'_>]) -> (String, String) {
        let mut modules = "path\tlayer\trequires\tdomains\n".to_owned();
        let sources: Vec<_> = rows
            .iter()
            .map(|(path, layer, imports, domains)| {
                modules += &format!("{path}\t{layer}\t-\t{domains}\n");
                let capability = if *layer == "core" { "pure" } else { "allocator" };
                serde_json::json!({"path": path, "layer": layer, "imports": imports, "capabilities": [capability]})
            })
            .collect();
        (
            serde_json::json!({ "sources": sources }).to_string(),
            modules,
        )
    }
    fn check(rows: &[Row<'_>]) -> Result<Vec<String>, String> {
        let (layers, modules) = files(rows);
        let units = catalog(&layers, &modules)?;
        Ok(shipped(&units)?.into_iter().map(str::to_owned).collect())
    }
    const CORE: Row<'_> = ("stdlib/core/a.atto", "core", &[], "general");
    const ACTOR: Row<'_> = (
        "stdlib/actor/x.atto",
        "actor",
        &["stdlib/core/a.atto"],
        "actors",
    );

    #[test]
    fn actors_may_use_the_library_and_are_never_shipped() {
        let std = (
            "stdlib/std/s.atto",
            "std",
            &["stdlib/core/a.atto"][..],
            "general",
        );
        let above = (
            "stdlib/actor/y.atto",
            "actor",
            &["stdlib/std/s.atto"][..],
            "actors",
        );
        // The layer decides, whatever the domain says.
        let untagged = ("stdlib/actor/z.atto", "actor", &[][..], "general");
        assert_eq!(
            check(&[CORE, std, ACTOR, above, untagged]).unwrap(),
            ["stdlib/core/a.atto", "stdlib/std/s.atto"]
        );
    }
    #[test]
    fn no_other_layer_may_use_actors() {
        for layer in ["core", "alloc", "std"] {
            let path = format!("stdlib/{layer}/b.atto");
            let error = check(&[
                CORE,
                ACTOR,
                (&path, layer, &["stdlib/actor/x.atto"], "general"),
            ])
            .unwrap_err();
            assert!(
                error.contains("imports stdlib/actor/x.atto (actor)"),
                "{error}"
            );
        }
    }
    #[test]
    fn a_shipped_unit_reaches_only_shipped_units() {
        let deploy = ("stdlib/core/d.atto", "core", &[][..], "hot_deployment");
        let direct = (
            "stdlib/std/b.atto",
            "std",
            &["stdlib/core/d.atto"][..],
            "general",
        );
        let indirect = (
            "stdlib/std/c.atto",
            "std",
            &["stdlib/std/b.atto"][..],
            "general",
        );
        assert_eq!(check(&[CORE, deploy]).unwrap(), ["stdlib/core/a.atto"]);
        let error = check(&[CORE, deploy, direct, indirect]).unwrap_err();
        assert!(error.contains("ships stdlib/std/b.atto"), "{error}");
    }
    #[test]
    fn the_two_catalogs_must_agree() {
        let (layers, modules) = files(&[CORE, ACTOR]);
        for (from, to, message) in [
            ("a.atto\tcore", "a.atto\tstd", "modules.tsv says std"),
            (
                "x.atto\tactor",
                "w.atto\tactor",
                "stdlib/actor/x.atto is not in modules.tsv",
            ),
            ("stdlib/actor/x", "stdlib/core/a", "duplicate module"),
        ] {
            let error = catalog(&layers, &modules.replace(from, to)).err().unwrap();
            assert!(error.contains(message), "{error}");
        }
        let extra = format!("{modules}stdlib/core/new.atto\tcore\t-\tgeneral\n");
        assert!(
            catalog(&layers, &extra)
                .err()
                .unwrap()
                .contains("has no layer entry")
        );
        let misplaced = ("stdlib/std/m.atto", "actor", &[][..], "actors");
        assert!(
            check(&[misplaced])
                .unwrap_err()
                .contains("path and layer actor disagree")
        );
        let unknown = ("stdlib/vm/m.atto", "tenant", &[][..], "general");
        assert!(check(&[unknown]).is_err());
        let missing = (
            "stdlib/std/m.atto",
            "std",
            &["stdlib/core/gone.atto"][..],
            "general",
        );
        assert!(check(&[missing]).unwrap_err().contains("imports unknown"));
    }
    #[test]
    fn capabilities_match_the_layer() {
        let (layers, modules) = files(&[CORE, ("stdlib/alloc/v.atto", "alloc", &[], "general")]);
        let with = |from: &str, to: &str| catalog(&layers.replace(from, to), &modules).err();
        assert_eq!(with("allocator", "pure"), None);
        assert!(
            with("allocator", "files")
                .unwrap()
                .contains("alloc must be pure")
        );
        assert!(
            with("pure", "allocator")
                .unwrap()
                .contains("core must be pure")
        );
    }
    #[test]
    fn a_lower_layer_may_not_import_a_higher_one() {
        let alloc = ("stdlib/alloc/v.atto", "alloc", &[][..], "general");
        let low = (
            "stdlib/core/l.atto",
            "core",
            &["stdlib/alloc/v.atto"][..],
            "general",
        );
        assert!(
            check(&[alloc, low])
                .unwrap_err()
                .contains("(core) imports stdlib/alloc/v.atto (alloc)")
        );
    }
}

//! The symbols a linked Mini guest may contain. This is `audit(path)` of
//! `ci/audit_guest.py`, which the shell and Python guest tests still use.
use std::collections::BTreeSet;

fn is_name(text: &str) -> bool {
    !text.starts_with(|c: char| c.is_ascii_digit())
        && !text.is_empty()
        && text.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}
/// `atto_mini_fn_<number>_<source name>`; returns the source name.
pub fn guest_function(symbol: &str) -> Option<&str> {
    let (number, name) = symbol.strip_prefix("atto_mini_fn_")?.split_once('_')?;
    (!number.is_empty() && number.bytes().all(|c| c.is_ascii_digit()) && is_name(name))
        .then_some(name)
}
const LINKER: [&str; 9] = [
    "__bss_start",
    "__bss_start__",
    "__bss_end__",
    "__end__",
    "_bss_end__",
    "_end",
    "_edata",
    "__data_start",
    "__executable_start",
];

/// `headers` is `readelf -W -h -l`, `symbols` is `readelf -W -s`.
pub fn audit(headers: &str, symbols: &str) -> Result<(), String> {
    let first = |line: &str| line.split_whitespace().next().map(str::to_owned);
    let kind = headers
        .lines()
        .find(|line| first(line).as_deref() == Some("Type:"));
    let is_static = kind.is_some_and(|line| line.split_whitespace().nth(1) == Some("EXEC"))
        && !headers
            .lines()
            .any(|line| matches!(first(line).as_deref(), Some("INTERP" | "DYNAMIC")));
    if !is_static {
        return Err("expected a static executable without a loader".into());
    }
    if !symbols.contains("Symbol table '.symtab'") {
        return Err("missing static symbol table".into());
    }
    let mut entries = BTreeSet::new();
    for line in symbols.lines() {
        let columns: Vec<_> = line.split_whitespace().collect();
        let Some(number) = columns.first().and_then(|word| word.strip_suffix(':')) else {
            continue;
        };
        if number == "0" || number.is_empty() || !number.bytes().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if columns.len() < 7 || columns[6] == "UND" {
            return Err("unresolved or malformed symbol".into());
        }
        let (kind, binding, name) = (columns[3], columns[4], columns[7..].join(" "));
        let known = match (kind, binding) {
            ("FILE" | "SECTION", _) => true,
            ("FUNC", "GLOBAL") if name == "_start" || name == "atto_mini_eval" => {
                if !entries.insert(name.clone()) {
                    return Err("duplicate entry symbol".into());
                }
                true
            }
            ("FUNC", "LOCAL") => guest_function(&name).is_some(),
            // Section boundaries of the linker, and AArch64 mapping symbols.
            ("NOTYPE", binding) => {
                let mapping = name.strip_prefix("$x").or_else(|| name.strip_prefix("$d"));
                LINKER.contains(&name.as_str())
                    || (binding == "LOCAL"
                        && mapping.is_some_and(|rest| rest.is_empty() || rest.starts_with('.')))
            }
            _ => false,
        };
        if !known {
            return Err(format!("unexpected linked symbol {name}"));
        }
    }
    if entries.len() != 2 {
        return Err("missing Mini entry symbols".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADERS: &str =
        "  Type:                              EXEC (Executable file)\n  LOAD 0x000000";
    fn symbols(rows: &[&str]) -> String {
        let mut text = "Symbol table '.symtab' contains 9 entries:\n   Num:    Value  Size Type Bind Vis Ndx Name\n     0: 0000000000000000     0 NOTYPE  LOCAL  DEFAULT  UND \n".to_owned();
        for (index, row) in rows.iter().enumerate() {
            let [kind, binding, section, name] = row.split(' ').collect::<Vec<_>>()[..] else {
                panic!("{row}")
            };
            text += &format!(
                "     {}: 0000000000401000     4 {kind} {binding} DEFAULT {section} {name}\n",
                index + 1
            );
        }
        text
    }
    const GOOD: [&str; 6] = [
        "FILE LOCAL ABS guest.c",
        "SECTION LOCAL 1 .text",
        "FUNC GLOBAL 1 _start",
        "FUNC GLOBAL 1 atto_mini_eval",
        "FUNC LOCAL 1 atto_mini_fn_0_identity",
        "NOTYPE GLOBAL 2 _end",
    ];

    #[test]
    fn a_static_guest_with_only_its_own_symbols_passes() {
        audit(HEADERS, &symbols(&GOOD)).unwrap();
    }
    #[test]
    fn every_other_symbol_fails() {
        for name in [
            "actor_spawn",
            "supervisor_restart",
            "atto_theatre",
            "tenant_vm_start",
            "unreviewed_service",
        ] {
            for row in [
                format!("FUNC GLOBAL 1 {name}"),
                format!("FUNC LOCAL 1 {name}"),
                format!("OBJECT GLOBAL 2 {name}"),
            ] {
                let mut rows = GOOD.to_vec();
                rows.push(&row);
                assert_eq!(
                    audit(HEADERS, &symbols(&rows)).unwrap_err(),
                    format!("unexpected linked symbol {name}")
                );
            }
        }
        for (row, message) in [
            ("FUNC GLOBAL UND actor_spawn", "unresolved"),
            ("FUNC GLOBAL 1 _start", "duplicate entry"),
            ("FUNC LOCAL 1 atto_mini_fn_x_identity", "unexpected"),
            ("NOTYPE GLOBAL 1 $x", "unexpected"),
        ] {
            let mut rows = GOOD.to_vec();
            rows.push(row);
            let error = audit(HEADERS, &symbols(&rows)).unwrap_err();
            assert!(error.contains(message), "{row}: {error}");
        }
    }
    #[test]
    fn the_file_must_be_static_and_unstripped() {
        let table = symbols(&GOOD);
        assert!(audit(&HEADERS.replace("EXEC", "DYN"), &table).is_err());
        assert!(audit(&format!("{HEADERS}\n  INTERP 0x1"), &table).is_err());
        assert!(audit(&format!("{HEADERS}\n  DYNAMIC 0x1"), &table).is_err());
        assert!(audit(HEADERS, "").unwrap_err().contains("symbol table"));
        assert!(
            audit(HEADERS, &symbols(&GOOD[..3]))
                .unwrap_err()
                .contains("entry symbols")
        );
    }
}

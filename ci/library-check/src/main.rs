//! Checks the shared library Mini uses, then compiles, links and runs the pinned
//! import guests. Run it from the repository root after `cargo build --release`.
//!
//! `--common <commit>` checks another commit of atto-common-source.
mod elf;
mod layers;

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const COMMON: &str = "879c6b45309a144a115f7e81b001749b5c51248e";
const PLATFORM: &str = "f8501202bcfceed94b35e0586b3ebc69dd5bc239";
const COMPILER: &str = "target/release/atto-mini";

type Outcome<T> = Result<T, Box<dyn Error>>;

fn require(ok: bool, message: impl std::fmt::Display) -> Outcome<()> {
    if ok {
        Ok(())
    } else {
        Err(message.to_string().into())
    }
}
/// Runs a program with `input`; `timeout` of coreutils bounds it.
fn output(seconds: u32, program: &[&str], input: &[u8]) -> Outcome<Output> {
    let mut child = Command::new("timeout")
        .arg(seconds.to_string())
        .args(program)
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    let input = input.to_vec();
    // A program may exit without reading; its status is what counts.
    let writer = std::thread::spawn(move || drop(stdin.write_all(&input)));
    let result = child.wait_with_output()?;
    drop(writer.join());
    Ok(result)
}
fn succeed(seconds: u32, program: &[&str], input: &[u8]) -> Outcome<Vec<u8>> {
    let result = output(seconds, program, input)?;
    let shown = String::from_utf8_lossy(&result.stderr);
    require(
        result.status.success(),
        format!("{}: {}\n{shown}", program.join(" "), result.status),
    )?;
    Ok(result.stdout)
}
fn text(path: &Path) -> Outcome<&str> {
    Ok(path.to_str().ok_or("path is not UTF-8")?)
}
fn sha256(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
/// The name Git gives these bytes.
fn blob(data: &[u8]) -> Outcome<String> {
    let id = succeed(20, &["git", "hash-object", "--no-filters", "--stdin"], data)?;
    Ok(String::from_utf8(id)?.trim().to_owned())
}

/// One commit of a public repository. Files are only read, never run.
struct Snapshot {
    path: PathBuf,
    commit: String,
}
impl Snapshot {
    fn fetch(root: &Path, repository: &str, commit: &str) -> Outcome<Self> {
        let path = root.join(repository);
        let url = format!("https://github.com/atto-lang/{repository}.git");
        succeed(20, &["git", "init", "-q", text(&path)?], b"")?;
        let git = ["git", "-C", text(&path)?, "-c", "credential.helper="];
        succeed(
            180,
            &[&git[..], &["fetch", "-q", "--depth=1", &url, commit]].concat(),
            b"",
        )?;
        let found = succeed(20, &[&git[..], &["rev-parse", "FETCH_HEAD"]].concat(), b"")?;
        require(
            String::from_utf8(found)?.trim() == commit,
            format!("{repository}: wrong commit"),
        )?;
        println!("{repository} {commit}");
        Ok(Self {
            path,
            commit: commit.to_owned(),
        })
    }
    fn read(&self, name: &str) -> Outcome<Vec<u8>> {
        let object = format!("{}:{name}", self.commit);
        succeed(
            20,
            &["git", "-C", text(&self.path)?, "cat-file", "blob", &object],
            b"",
        )
    }
    fn read_text(&self, name: &str) -> Outcome<String> {
        Ok(String::from_utf8(self.read(name)?)?)
    }
}

/// The library's layers hold, and the vendored unit is the pinned one.
fn check_library(common: &Snapshot, pin: &Value) -> Outcome<()> {
    let units = layers::catalog(
        &common.read_text("contracts/library-layers-v1.json")?,
        &common.read_text("contracts/stdlib-profiles-v1/modules.tsv")?,
    )?;
    let shipped = layers::shipped(&units)?;
    let actors = units.values().filter(|unit| unit.layer == "actor").count();
    println!(
        "catalog entries {}, for Mini {}, actor layer {actors}",
        units.len(),
        shipped.len()
    );

    let lock: Value = serde_json::from_slice(&fs::read("vendor/atto-stdlib/lock.json")?)?;
    let tree = succeed(
        20,
        &[
            "git",
            "-C",
            text(&common.path)?,
            "rev-parse",
            &format!("{}^{{tree}}", common.commit),
        ],
        b"",
    )?;
    require(
        lock["upstream"]["commit"] == common.commit
            && lock["upstream"]["tree"] == String::from_utf8(tree)?.trim(),
        "lock.json differs from the independently pinned common-source Git tree",
    )?;
    let expected = [
        (
            "stdlib/core/budget_growth_v2.atto",
            "5d5d6baf82a03f6f46864f3bd461ed24a00b854d0f349606b817af7f3f86eba7",
        ),
        (
            "stdlib/core/html_text_width_v1.atto",
            "5269bef3fc9214df54da131d68ca681ec1f531f0aeb4c4d0eb56d4d1ee5d0459",
        ),
        (
            "stdlib/core/identity.atto",
            "bed9da0b8cc8c9bee0e6e7fe302df1a1b2734699fd220f59af8a52ac67c18688",
        ),
        (
            "stdlib/core/perf_ids.atto",
            "b5dc78d384ff747b35c38b512fba14a17ada610d85374ac0242797165c00ff8e",
        ),
        (
            "stdlib/core/u32_endian.atto",
            "68c318400ae3d94689ae81d0fd6bf0e29f54990def2ddd859732a2fd9825090c",
        ),
    ];
    let locked = lock["units"].as_array().ok_or("lock.json has no units")?;
    require(
        locked.len() == expected.len(),
        "unexpected bootstrap closure",
    )?;
    for (path, reviewed_hash) in expected {
        let mut matches = locked.iter().filter(|unit| unit["source"] == path);
        let unit = matches.next().ok_or_else(|| format!("missing {path}"))?;
        require(matches.next().is_none(), format!("duplicate {path}"))?;
        require(shipped.contains(path), format!("Mini does not ship {path}"))?;
        require(
            units[path].layer == "core" && units[path].imports.is_empty(),
            path,
        )?;
        let output = format!(
            "library/{}",
            path.strip_prefix("stdlib/").ok_or("invalid source path")?
        );
        require(unit["output"] == output, format!("{path}: output"))?;
        let data = common.read(path)?;
        let local = fs::read(&output)?;
        require(data == local, format!("{path}: vendored bytes differ"))?;
        let digest = sha256(&data);
        require(
            reviewed_hash == digest
                && unit["source_sha256"] == digest
                && unit["output_sha256"] == digest,
            format!("{path}: digest"),
        )?;
        // Preserve the historical platform identity contract by proving the
        // reviewed identity bytes are unchanged, rather than replacing it.
        if path == "stdlib/core/identity.atto" {
            require(
                pin["path"] == path && pin["gitBlob"] == blob(&data)? && pin["sha256"] == digest,
                format!("{path}: historical contract bytes"),
            )?;
        }
        println!("adopted {path} {}", blob(&data)?);
    }
    Ok(())
}

/// What must happen to a guest.
enum Expect {
    /// Exits with 42; says whether the library function is linked in.
    Runs {
        uses_library: bool,
    },
    Rejected,
}
fn check_guest(root: &Path, name: &str, data: &[u8], expect: Expect) -> Outcome<()> {
    let result = output(20, &[COMPILER, "emit-object"], data)?;
    let shown = String::from_utf8_lossy(&result.stderr);
    let Expect::Runs { uses_library } = expect else {
        let known = [
            "E_MINI_PARSE:",
            "E_MINI_IMPORT:",
            "E_MINI_PROFILE:",
            "E_MINI_HIR:",
        ];
        require(
            result.status.code() == Some(1)
                && result.stdout.is_empty()
                && known.iter().any(|prefix| shown.starts_with(prefix)),
            format!("{name}: {} {shown}", result.status),
        )?;
        println!("{name} {} rejected without artifact", blob(data)?);
        return Ok(());
    };
    require(result.status.success(), format!("{name}: {shown}"))?;
    let (object, guest) = (root.join("guest.o"), root.join("guest"));
    fs::write(&object, &result.stdout)?;
    let (object, guest) = (text(&object)?, text(&guest)?);
    let start = "runtime/linux_x86_64_start.S";
    succeed(
        20,
        &["cc", "-nostdlib", "-static", start, object, "-o", guest],
        b"",
    )?;
    let headers = String::from_utf8(succeed(20, &["readelf", "-W", "-h", "-l", guest], b"")?)?;
    let symbols = String::from_utf8(succeed(20, &["readelf", "-W", "-s", guest], b"")?)?;
    elf::audit(&headers, &symbols).map_err(|error| format!("{name}: {error}"))?;
    let linked = symbols
        .lines()
        .filter_map(|line| line.split_whitespace().last())
        .filter(|symbol| elf::guest_function(symbol) == Some("identity"))
        .count();
    require(
        linked == usize::from(uses_library),
        format!("{name}: identity linked {linked} times"),
    )?;
    let status = output(5, &[guest], b"")?.status;
    require(status.code() == Some(42), format!("{name}: {status}"))?;
    println!(
        "{name} {} exit 42 {}",
        blob(data)?,
        sha256(&fs::read(guest)?)
    );
    Ok(())
}

fn check(root: &Path, common: &str) -> Outcome<()> {
    let platform = Snapshot::fetch(root, "atto-platform-conformance", PLATFORM)?;
    let common = Snapshot::fetch(root, "atto-common-source", common)?;
    let contract = platform.read("contracts/atto-library-profile-import-candidates-v2.json")?;
    let contract: Value = serde_json::from_slice(&contract)?;
    check_library(&common, &contract["canonicalSource"])?;

    let mut expected = vec![
        ("identity-typed", Some(true)),
        ("identity-unused", Some(false)),
        ("identity-unimported", None),
        ("identity-wrong-arity", None),
        ("identity-duplicate", None),
        ("identity-collision", None),
        ("mini-deploy-excluded", None),
        ("mini-timeseries-excluded", None),
        ("mini-actor-excluded", None),
    ];
    for case in contract["cases"]
        .as_array()
        .ok_or("contract without cases")?
    {
        let name = case["id"].as_str().ok_or("case without id")?;
        let at = expected.iter().position(|(known, _)| *known == name);
        let (_, uses) = expected.remove(at.ok_or_else(|| format!("unexpected case {name}"))?);
        let data = platform.read(case["file"].as_str().ok_or("case without file")?)?;
        require(case["gitBlob"] == blob(&data)?, format!("{name}: blob"))?;
        let outcome = if uses.is_some() {
            "EXECUTE_RETURN_42"
        } else {
            "REJECT_NO_ARTIFACT"
        };
        require(case["expected"] == outcome, format!("{name}: expectation"))?;
        let expect = uses.map_or(Expect::Rejected, |uses_library| Expect::Runs {
            uses_library,
        });
        check_guest(root, name, &data, expect)?;
    }
    require(expected.is_empty(), format!("missing cases {expected:?}"))?;
    for (kind, call) in [
        ("fnc identity as id", "id"),
        ("identity", "identity.identity"),
        ("namespace identity as lib", "lib.identity"),
        ("ns identity as lib", "lib.identity"),
    ] {
        for selector in ["core.identity", "'core.identity'", "\"core.identity\""] {
            let source =
                format!("import {kind} from {selector}; pub fnc main():int{{return {call}(42);}}");
            let expect = Expect::Runs { uses_library: true };
            check_guest(
                root,
                &format!("{kind} {selector}"),
                source.as_bytes(),
                expect,
            )?;
        }
    }
    Ok(())
}

fn main() -> Outcome<()> {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let common = match &arguments[..] {
        [] => COMMON,
        [flag, commit] if flag == "--common" => commit,
        _ => return Err("usage: atto-mini-library-check [--common COMMIT]".into()),
    };
    let made = succeed(5, &["mktemp", "-d"], b"")?;
    let root = PathBuf::from(String::from_utf8(made)?.trim());
    let result = check(&root, common);
    fs::remove_dir_all(&root)?;
    result
}

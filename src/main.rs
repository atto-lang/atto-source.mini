//! Stage 0 only: a closed literal-return grammar and freestanding object emission.
//! No JIT, interpreter, guest heap, actor runtime, or full-language claim.
#![forbid(unsafe_code)]
use cranelift_codegen::ir::{AbiParam, InstBuilder, types};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};
use std::io::{Read, Write};

const LIMIT: usize = 4096;

// Deliberately narrow bootstrap grammar, not the canonical shared frontend.
// Reject unsupported tokens, comments, declarations, and trailing source.
// Token boundaries prevent accepting e.g. fncmain or return42.
fn tokens(source: &str) -> Result<Vec<&str>, String> {
    if source.len() > LIMIT || !source.is_ascii() {
        return Err("E_MINI_STAGE0: source limit or non-ASCII input".into());
    }
    let bytes = source.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        let start = i;
        match bytes[i] {
            x if x.is_ascii_whitespace() => { i += 1; continue; }
            x if x.is_ascii_alphabetic() || x == b'_' => {
                i += 1;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') { i += 1; }
            }
            x if x.is_ascii_digit() => {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
            }
            b'-' if bytes.get(i + 1) == Some(&b'>') => i += 2,
            b'(' | b')' | b'{' | b'}' | b';' | b'-' => i += 1,
            _ => return Err("E_MINI_STAGE0: unsupported token".into()),
        }
        out.push(&source[start..i]);
    }
    Ok(out)
}

fn parse(source: &str) -> Result<i64, String> {
    let t = tokens(source)?;
    let literal = match t.as_slice() {
        ["fnc", "main", "(", ")", "->", "int", "{", "return", n, ";", "}"] => (*n).to_owned(),
        ["fnc", "main", "(", ")", "->", "int", "{", "return", "-", n, ";", "}"] => format!("-{n}"),
        _ => return Err("E_MINI_STAGE0: only fnc main() -> int { return INTEGER; } is supported".into()),
    };
    let digits = literal.strip_prefix('-').unwrap_or(&literal);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err("E_MINI_STAGE0: expected integer literal".into());
    }
    literal.parse().map_err(|_| "E_MINI_STAGE0: integer out of range".into())
}

fn emit(value: i64) -> Result<Vec<u8>, String> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("E_MINI_TARGET: stage 0 supports Linux x86_64 only".into());
    }
    let mut flags = settings::builder();
    flags.set("is_pic", "true").map_err(|e| e.to_string())?;
    let isa = cranelift_native::builder().map_err(|e| e.to_string())?
        .finish(settings::Flags::new(flags)).map_err(|e| e.to_string())?;
    let mut module = ObjectModule::new(ObjectBuilder::new(
        isa, "atto_mini", default_libcall_names()).map_err(|e| e.to_string())?);
    let mut sig = module.make_signature();
    sig.returns.push(AbiParam::new(types::I64));
    let id = module.declare_function("atto_mini_guest_main", Linkage::Export, &sig)
        .map_err(|e| e.to_string())?;
    let mut ctx = module.make_context();
    ctx.func.signature = sig;
    let mut fb = FunctionBuilderContext::new();
    let mut b = FunctionBuilder::new(&mut ctx.func, &mut fb);
    let entry = b.create_block();
    b.switch_to_block(entry);
    let v = b.ins().iconst(types::I64, value);
    b.ins().return_(&[v]);
    b.seal_all_blocks();
    b.finalize(module.target_config());
    cranelift_codegen::verify_function(&ctx.func, module.isa()).map_err(|e| e.to_string())?;
    module.define_function(id, &mut ctx).map_err(|e| e.to_string())?;
    module.finish().emit().map_err(|e| e.to_string())
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 1 && args[0] == "--version" {
        println!("atto-mini {} (uncertified stage 0)", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.len() != 1 || args[0] != "emit-object" {
        return Err("usage: atto-mini emit-object < source.atto > guest.o".into());
    }
    let mut source = String::new();
    std::io::stdin().lock().take((LIMIT + 1) as u64).read_to_string(&mut source)
        .map_err(|e| e.to_string())?;
    let value = parse(&source)?;
    let object = emit(value)?;
    std::io::stdout().lock().write_all(&object).map_err(|e| e.to_string())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_literals_and_token_boundaries() {
        for n in [i64::MIN, -1, 0, 7, 42, i64::MAX] {
            assert_eq!(parse(&format!("fnc main()->int{{return {n};}}")).unwrap(), n);
        }
        for source in [
            "fnc main()->int{return 9223372036854775808;}",
            "fnc main()->int{return -9223372036854775809;}",
            "fncmain()->int{return 1;}",
            "fnc main()->int{return1;}",
            "fnc main()->int{return 1;} trailing",
            "fnc main()->int{return 1+2;}",
            "define actor A as end",
            "fnc main()->int{return eval(1);}",
            "fnc main()->int{return x;}",
            "fnc main()->int{return 1;};",
        ] { assert!(parse(source).is_err(), "{source}"); }
        assert!(parse(&" ".repeat(LIMIT + 1)).is_err());
    }
}

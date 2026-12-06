//! Stage 1: bounded checked i64 constant expressions emitted as a native object.
#![forbid(unsafe_code)]
mod expr;
use cranelift_codegen::ir::{AbiParam, InstBuilder, types};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};
use std::io::{Read, Write};
const LIMIT: usize = 4096;
fn emit(value: i64) -> Result<Vec<u8>, String> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("E_MINI_TARGET: stage 1 supports Linux x86_64 only".into());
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
        println!("atto-mini {} (uncertified stage 1)", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.len() != 1 || args[0] != "emit-object" {
        return Err("usage: atto-mini emit-object < source.atto > guest.o".into());
    }
    let mut source = String::new();
    std::io::stdin().lock().take((LIMIT + 1) as u64).read_to_string(&mut source)
        .map_err(|e| format!("E_MINI_STAGE1: source read failed: {}", e))?;
    if source.len() > LIMIT { return Err("E_MINI_STAGE1: source limit exceeded".into()); }
    let value = expr::compile_constant_program(&source)?;
    let object = emit(value)?;
    std::io::stdout().lock().write_all(&object).map_err(|e| e.to_string())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{}", e);
        std::process::exit(1);
    }
}

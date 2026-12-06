//! Stage 2: runtime-parameter checked i64 expressions -> Cranelift object.
#![forbid(unsafe_code)]
mod expr;
use cranelift_codegen::ir::BlockArg;
use cranelift_codegen::ir::{AbiParam, InstBuilder, MemFlagsData, types};
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};
use std::io::{Read, Write};

const LIMIT: usize = 4096;
const STATUS_OK: i32 = 0;
const STATUS_OVERFLOW: i32 = 1;
const STATUS_DIV_ZERO: i32 = 2;

fn emit(program: &expr::Program) -> Result<Vec<u8>, String> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("E_MINI_TARGET: stage 2 supports Linux x86_64 only".into());
    }
    let mut flags = settings::builder();
    flags.set("is_pic", "true").map_err(|e| e.to_string())?;
    let isa = cranelift_native::builder().map_err(|e| e.to_string())?
        .finish(settings::Flags::new(flags)).map_err(|e| e.to_string())?;
    let builder = ObjectBuilder::new(isa, "atto_mini", default_libcall_names()).map_err(|e| e.to_string())?;
    let mut module = ObjectModule::new(builder);
    let mut sig = module.make_signature();
    for _ in &program.params { sig.params.push(AbiParam::new(types::I64)); }
    sig.params.push(AbiParam::new(module.target_config().pointer_type()));
    sig.returns.push(AbiParam::new(types::I32));
    let id = module.declare_function("atto_mini_eval", Linkage::Export, &sig).map_err(|e| e.to_string())?;
    let mut ctx = module.make_context();
    ctx.func.signature = sig;
    let mut fb = FunctionBuilderContext::new();
    let mut b = FunctionBuilder::new(&mut ctx.func, &mut fb);
    let entry = b.create_block();
    b.append_block_params_for_function_params(entry);
    b.switch_to_block(entry);
    let args = b.block_params(entry).to_vec();
    let out_ptr = *args.last().ok_or("E_MINI_INTERNAL: missing output pointer")?;

    let overflow_block = b.create_block();
    let zero_block = b.create_block();

    fn lower(
        e: &expr::Expr,
        b: &mut FunctionBuilder,
        args: &[cranelift_codegen::ir::Value],
        overflow_block: cranelift_codegen::ir::Block,
        zero_block: cranelift_codegen::ir::Block,
    ) -> Result<cranelift_codegen::ir::Value, String> {
        use expr::{Expr, Op};
        use cranelift_codegen::ir::InstBuilder;
        match e {
            Expr::Literal(n) => Ok(b.ins().iconst(types::I64, *n)),
            Expr::Param(i) => args.get(*i).copied().ok_or_else(|| "E_MINI_INTERNAL: bad parameter index".into()),
            Expr::Neg(x) => {
                let value = lower(x, b, args, overflow_block, zero_block)?;
                let zero = b.ins().iconst(types::I64, 0);
                let (result, overflow) = b.ins().ssub_overflow(zero, value);
                let ok = b.create_block();
                b.ins().brif(overflow, overflow_block, &[], ok, &[]);
                b.switch_to_block(ok);
                b.seal_block(ok);
                Ok(result)
            }
            Expr::Binary(op, left, right) => {
                let a = lower(left, b, args, overflow_block, zero_block)?;
                let c = lower(right, b, args, overflow_block, zero_block)?;
                match op {
                    Op::Add | Op::Sub | Op::Mul => {
                        let (value, overflow) = match op {
                            Op::Add => b.ins().sadd_overflow(a, c),
                            Op::Sub => b.ins().ssub_overflow(a, c),
                            Op::Mul => b.ins().smul_overflow(a, c),
                            _ => unreachable!(),
                        };
                        let ok = b.create_block();
                        b.ins().brif(overflow, overflow_block, &[], ok, &[]);
                        b.switch_to_block(ok);
                        b.seal_block(ok);
                        Ok(value)
                    }
                    Op::Div | Op::Rem => {
                        let zero = b.ins().iconst(types::I64, 0);
                        let is_zero = b.ins().icmp(IntCC::Equal, c, zero);
                        let nonzero = b.create_block();
                        b.ins().brif(is_zero, zero_block, &[], nonzero, &[]);
                        b.switch_to_block(nonzero);
                        b.seal_block(nonzero);
                        let min = b.ins().icmp_imm_s(IntCC::Equal, a, i64::MIN);
                        let minus_one = b.ins().icmp_imm_s(IntCC::Equal, c, -1);
                        let bad = b.ins().band(min, minus_one);
                        let safe = b.create_block();
                        if matches!(op, Op::Div) {
                            b.ins().brif(bad, overflow_block, &[], safe, &[]);
                        } else {
                            // MIN % -1 is mathematically zero; bypass the trapping machine op.
                            let normal = b.create_block();
                            let done = b.create_block();
                            b.append_block_param(done, types::I64);
                            b.ins().brif(bad, done, &[BlockArg::Value(zero)], normal, &[]);
                            b.switch_to_block(normal);
                            b.seal_block(normal);
                            let rem = b.ins().srem(a, c);
                            b.ins().jump(done, &[cranelift_codegen::ir::BlockArg::Value(rem)]);
                            b.switch_to_block(done);
                            b.seal_block(done);
                            return Ok(b.block_params(done)[0]);
                        }
                        b.switch_to_block(safe);
                        b.seal_block(safe);
                        if matches!(op, Op::Div) { Ok(b.ins().sdiv(a, c)) }
                        else { Ok(b.ins().srem(a, c)) }
                    }
                }
            }
        }
    }

    let value = lower(&program.result, &mut b, &args[..args.len()-1], overflow_block, zero_block)?;
    b.ins().store(MemFlagsData::new(), value, out_ptr, 0);
    let ok_status = b.ins().iconst(types::I32, STATUS_OK as i64);
    b.ins().return_(&[ok_status]);

    b.switch_to_block(overflow_block);
    let overflow_status = b.ins().iconst(types::I32, STATUS_OVERFLOW as i64);
    b.ins().return_(&[overflow_status]);
    b.switch_to_block(zero_block);
    let zero_status = b.ins().iconst(types::I32, STATUS_DIV_ZERO as i64);
    b.ins().return_(&[zero_status]);

    b.seal_all_blocks();
    b.finalize(module.target_config());
    cranelift_codegen::verify_function(&ctx.func, module.isa()).map_err(|e| format!("CLIF verification failed: {e}"))?;
    module.define_function(id, &mut ctx).map_err(|e| e.to_string())?;
    module.finish().emit().map_err(|e| e.to_string())
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 1 && args[0] == "--version" {
        println!("atto-mini {} (uncertified stage 2)", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.len() != 1 || args[0] != "emit-object" {
        return Err("usage: atto-mini emit-object < source.atto > guest.o".into());
    }
    let mut source = String::new();
    std::io::stdin().lock().take((LIMIT + 1) as u64).read_to_string(&mut source)
        .map_err(|e| format!("E_MINI_STAGE2: source read failed: {e}"))?;
    if source.len() > LIMIT { return Err("E_MINI_STAGE2: source limit exceeded".into()); }
    let program = expr::parse_program(&source)?;
    let object = emit(&program)?;
    std::io::stdout().lock().write_all(&object).map_err(|e| e.to_string())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

//! Stage 3: typed HIR -> verified stack MIR -> Cranelift native object.
#![forbid(unsafe_code)]
mod expr;
mod hir;
mod mir;

use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{AbiParam, InstBuilder, MemFlagsData, types};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};
use std::io::{Read, Write};

const LIMIT: usize = 4096;
const STATUS_OK: i32 = 0;
const STATUS_OVERFLOW: i32 = 1;
const STATUS_DIV_ZERO: i32 = 2;

fn emit(program: &mir::Program) -> Result<Vec<u8>, String> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("E_MINI_TARGET: stage 3 supports Linux x86_64 only".into());
    }
    if program.result_type != hir::Type::I64 {
        return Err("E_MINI_CODEGEN: unsupported result type".into());
    }
    let mut flags = settings::builder();
    flags.set("is_pic", "true").map_err(|e| e.to_string())?;
    let isa = cranelift_native::builder().map_err(|e| e.to_string())?
        .finish(settings::Flags::new(flags)).map_err(|e| e.to_string())?;
    let builder = ObjectBuilder::new(isa, "atto_mini", default_libcall_names()).map_err(|e| e.to_string())?;
    let mut module = ObjectModule::new(builder);
    let mut sig = module.make_signature();
    for _ in 0..program.parameter_count { sig.params.push(AbiParam::new(types::I64)); }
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
    let mut values = Vec::with_capacity(program.max_stack);
    let mut local_values: Vec<Option<cranelift_codegen::ir::Value>> = vec![None; program.local_count];

    for ins in &program.instructions {
        use mir::Instruction as I;
        match ins {
            I::ConstI64(n) => values.push(b.ins().iconst(types::I64, *n)),
            I::LoadParameter(i) => {
                let value = args.get(*i).copied()
                    .ok_or_else(|| "E_MINI_INTERNAL: bad parameter index".to_string())?;
                values.push(value);
            }
            I::LoadLocal(i) => {
                let value = local_values.get(*i).and_then(|slot| *slot)
                    .ok_or_else(|| "E_MINI_INTERNAL: read of uninitialized MIR local".to_string())?;
                values.push(value);
            }
            I::StoreLocal(i) => {
                let value = values.pop().ok_or("E_MINI_INTERNAL: MIR stack underflow")?;
                let slot = local_values.get_mut(*i)
                    .ok_or_else(|| "E_MINI_INTERNAL: MIR local index out of range".to_string())?;
                if slot.is_some() { return Err("E_MINI_INTERNAL: MIR local initialized twice".into()); }
                *slot = Some(value);
            }
            I::NegChecked => {
                let value = values.pop().ok_or("E_MINI_INTERNAL: MIR stack underflow")?;
                let zero = b.ins().iconst(types::I64, 0);
                let (result, overflow) = b.ins().ssub_overflow(zero, value);
                let ok = b.create_block();
                b.ins().brif(overflow, overflow_block, &[], ok, &[]);
                b.switch_to_block(ok);
                b.seal_block(ok);
                values.push(result);
            }
            I::AddChecked | I::SubChecked | I::MulChecked => {
                let right = values.pop().ok_or("E_MINI_INTERNAL: MIR stack underflow")?;
                let left = values.pop().ok_or("E_MINI_INTERNAL: MIR stack underflow")?;
                let (result, overflow) = match ins {
                    I::AddChecked => b.ins().sadd_overflow(left, right),
                    I::SubChecked => b.ins().ssub_overflow(left, right),
                    I::MulChecked => b.ins().smul_overflow(left, right),
                    _ => unreachable!(),
                };
                let ok = b.create_block();
                b.ins().brif(overflow, overflow_block, &[], ok, &[]);
                b.switch_to_block(ok);
                b.seal_block(ok);
                values.push(result);
            }
            I::DivChecked => {
                let right = values.pop().ok_or("E_MINI_INTERNAL: MIR stack underflow")?;
                let left = values.pop().ok_or("E_MINI_INTERNAL: MIR stack underflow")?;
                let zero = b.ins().iconst(types::I64, 0);
                let is_zero = b.ins().icmp(IntCC::Equal, right, zero);
                let nonzero = b.create_block();
                b.ins().brif(is_zero, zero_block, &[], nonzero, &[]);
                b.switch_to_block(nonzero);
                b.seal_block(nonzero);
                let min = b.ins().icmp_imm_s(IntCC::Equal, left, i64::MIN);
                let minus_one = b.ins().icmp_imm_s(IntCC::Equal, right, -1);
                let overflow = b.ins().band(min, minus_one);
                let safe = b.create_block();
                b.ins().brif(overflow, overflow_block, &[], safe, &[]);
                b.switch_to_block(safe);
                b.seal_block(safe);
                values.push(b.ins().sdiv(left, right));
            }
        }
    }
    if values.len() != 1 { return Err("E_MINI_INTERNAL: invalid verified MIR result stack".into()); }
    b.ins().store(MemFlagsData::new(), values[0], out_ptr, 0);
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
    cranelift_codegen::verify_function(&ctx.func, module.isa())
        .map_err(|e| format!("CLIF verification failed: {e}"))?;
    module.define_function(id, &mut ctx).map_err(|e| e.to_string())?;
    module.finish().emit().map_err(|e| e.to_string())
}

fn compile_source(source: &str) -> Result<Vec<u8>, String> {
    let ast = expr::parse_program(source)?;
    let typed = hir::lower(&ast)?;
    let middle = mir::lower(&typed)?;
    emit(&middle)
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 1 && args[0] == "--version" {
        println!("atto-mini {} (uncertified stage 3 HIR/MIR)", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.len() != 1 || args[0] != "emit-object" {
        return Err("usage: atto-mini emit-object < source.atto > guest.o".into());
    }
    let mut source = String::new();
    std::io::stdin().lock().take((LIMIT + 1) as u64).read_to_string(&mut source)
        .map_err(|e| format!("E_MINI_STAGE3: source read failed: {e}"))?;
    if source.len() > LIMIT { return Err("E_MINI_STAGE3: source limit exceeded".into()); }
    let object = compile_source(&source)?;
    std::io::stdout().lock().write_all(&object).map_err(|e| e.to_string())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod pipeline_tests {
    use super::*;
    #[test]
    fn locals_flow_through_ast_hir_mir_and_codegen() {
        let source="pub fnc main(int p): int { int x = p; const int y = x * 6; return y; }";
        let ast=expr::parse_program(source).unwrap();
        let typed=hir::lower(&ast).unwrap();
        let middle=mir::lower(&typed).unwrap();
        assert_eq!(middle.local_count,2);
        assert_eq!(middle.result_type,hir::Type::I64);
        assert!(middle.instructions.contains(&mir::Instruction::StoreLocal(0)));
        assert!(middle.instructions.contains(&mir::Instruction::LoadLocal(1)));
        assert!(emit(&middle).is_ok());
    }

    #[test]
    fn ast_hir_mir_codegen_pipeline_is_wired_for_runtime_parameters() {
        let ast = expr::parse_program("pub fnc main(a:int,b:int): int { return a+b*2; }").unwrap();
        let typed = hir::lower(&ast).unwrap();
        let middle = mir::lower(&typed).unwrap();
        assert_eq!(middle.parameter_count, 2);
        assert_eq!(middle.result_type, hir::Type::I64);
        assert_eq!(middle.instructions.len(), 5);
    }
}

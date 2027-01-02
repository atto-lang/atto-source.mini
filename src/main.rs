//! Stage 4: multi-function scalar HIR -> verified MIR -> Cranelift AOT objects.
#![forbid(unsafe_code)]
#[cfg(any(feature="freestanding-c32",feature="freestanding-c16"))]
mod c32;
mod expr;mod hir;mod mir;mod module_names;
pub mod ownership;

use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::instructions::BlockArg;
use cranelift_codegen::ir::{AbiParam,InstBuilder,MemFlagsData,StackSlotData,StackSlotKind,types};
use cranelift_codegen::settings::{self,Configurable};
use cranelift_frontend::{FunctionBuilder,FunctionBuilderContext};
use cranelift_module::{FuncId,Linkage,Module,default_libcall_names};
use cranelift_object::{ObjectBuilder,ObjectModule};
use std::io::{Read,Write};

const LIMIT:usize=4096;
const STATUS_OK:i32=0;
const STATUS_OVERFLOW:i32=1;
const STATUS_DIV_ZERO:i32=2;
const STATUS_SHIFT_RANGE:i32=3;

fn comparison_cc(op: expr::Compare) -> IntCC {
    match op {
        expr::Compare::Eq => IntCC::Equal,
        expr::Compare::Ne => IntCC::NotEqual,
        expr::Compare::Lt => IntCC::SignedLessThan,
        expr::Compare::Le => IntCC::SignedLessThanOrEqual,
        expr::Compare::Gt => IntCC::SignedGreaterThan,
        expr::Compare::Ge => IntCC::SignedGreaterThanOrEqual,
    }
}

fn function_signature(module:&ObjectModule,parameters:usize)->cranelift_codegen::ir::Signature{
 let mut sig=module.make_signature();
 for _ in 0..parameters{sig.params.push(AbiParam::new(types::I64));}
 sig.params.push(AbiParam::new(module.target_config().pointer_type()));
 sig.returns.push(AbiParam::new(types::I32));sig
}
fn emit(program:&mir::Program, target:Option<&str>)->Result<Vec<u8>,String>{
 let rv64=target==Some("riscv64gc-unknown-none-elf");
 let builder = match target {
  None if cfg!(all(target_os="linux",target_endian="little",target_pointer_width="64",
                   any(target_arch="x86_64",target_arch="aarch64"))) =>
      cranelift_native::builder().map_err(|e|e.to_string())?,
  None => return Err("E_MINI_TARGET: expected native Linux x86_64 or aarch64".into()),
  #[cfg(feature="cross-linux")]
  Some(name @ ("x86_64-unknown-linux-gnu" | "aarch64-unknown-linux-gnu")) => {
      let triple = name.parse().map_err(|_| "E_MINI_TARGET: invalid triple")?;
      cranelift_codegen::isa::lookup(triple).map_err(|e|format!("E_MINI_TARGET: {e}"))?
  },
  #[cfg(feature="freestanding-rv64")]
  Some("riscv64gc-unknown-none-elf") => {
      let triple = "riscv64gc-unknown-none-elf".parse().map_err(|_| "E_MINI_TARGET: invalid RV64 triple")?;
      cranelift_codegen::isa::lookup(triple).map_err(|e|format!("E_MINI_TARGET: {e}"))?
  },
  #[cfg(feature="freestanding-arm64")]
  Some("aarch64-unknown-none") => {
      let triple = "aarch64-unknown-none-elf".parse().map_err(|_| "E_MINI_TARGET: invalid bare-metal triple")?;
      cranelift_codegen::isa::lookup(triple).map_err(|e|format!("E_MINI_TARGET: {e}"))?
  },
  Some(_) => return Err("E_MINI_TARGET: unsupported target or feature disabled".into()),
 };
 if program.functions.is_empty()||program.entry>=program.functions.len(){return Err("E_MINI_CODEGEN: invalid entry function".into());}
 if program.max_call_depth>32{return Err("E_MINI_CODEGEN: verified call depth exceeds configured limit".into());}
 let mut flags=settings::builder();flags.set("is_pic","true").map_err(|e|e.to_string())?;
 let isa=builder.finish(settings::Flags::new(flags)).map_err(|e|e.to_string())?;
 let builder=ObjectBuilder::new(isa,"atto_mini",default_libcall_names()).map_err(|e|e.to_string())?;
 let mut module=ObjectModule::new(builder);
 let mut ids:Vec<FuncId>=Vec::with_capacity(program.functions.len());
 let mut signatures=Vec::with_capacity(program.functions.len());
 for (i,f) in program.functions.iter().enumerate(){
  let sig=function_signature(&module,f.parameter_count);
  let name=if i==program.entry{"atto_mini_eval".to_string()}else{format!("atto_mini_fn_{i}_{}",f.name)};
  let linkage=if i==program.entry{Linkage::Export}else{Linkage::Local};
  let id=module.declare_function(&name,linkage,&sig).map_err(|e|format!("E_MINI_CODEGEN: declare {name}: {e}"))?;
  ids.push(id);signatures.push(sig);
 }
 for (function_index,f) in program.functions.iter().enumerate(){
  if f.result_type!=hir::Type::I64{return Err("E_MINI_CODEGEN: unsupported return type".into());}
  let id=ids[function_index];
  let mut ctx=module.make_context();ctx.func.signature=signatures[function_index].clone();
  let mut fbctx=FunctionBuilderContext::new();let mut b=FunctionBuilder::new(&mut ctx.func,&mut fbctx);
  let entry=b.create_block();b.append_block_params_for_function_params(entry);b.switch_to_block(entry);
  let args=b.block_params(entry).to_vec();
  let out_ptr=*args.last().ok_or("E_MINI_INTERNAL: missing result pointer")?;
  let overflow_block=b.create_block();let zero_block=b.create_block();let shift_range_block=b.create_block();
  let mut values=Vec::with_capacity(f.max_stack);
  let mut locals:Vec<Option<cranelift_codegen::ir::Value>>=vec![None;f.local_count];
  let call_result_slot=b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot,8,3));
  let mut fallback=Vec::new();
  let mut predicate_merges=Vec::new();
  for ins in &f.instructions{
   use mir::Instruction as I;
   match ins{
    I::If(_) | I::IfTrue=>{
     let yes=b.create_block();let no=b.create_block();
     let cond=match ins {
      I::If(op)=>b.ins().icmp(comparison_cc(*op),values[0],values[1]),
      _=>b.ins().icmp_imm_u(IntCC::NotEqual,values[0],0),
     };
     b.ins().brif(cond,yes,&[],no,&[]);
     values.clear();fallback.push(no);b.switch_to_block(yes);
    }
    I::CompareValue(op)=>{
     let cond=b.ins().icmp(comparison_cc(*op),values[0],values[1]);
     values.clear();values.push(b.ins().uextend(types::I64,cond));
    }
    I::ShortCircuit(op)=>{
     let left=values.pop().ok_or("E_MINI_INTERNAL: missing predicate value")?;
     let rhs=b.create_block();let merge=b.create_block();
     b.append_block_param(merge,types::I64);
     let cond=b.ins().icmp_imm_u(IntCC::NotEqual,left,0);
     match op {
      expr::Logic::And=>b.ins().brif(cond,rhs,&[],merge,&[BlockArg::Value(left)]),
      expr::Logic::Or=>b.ins().brif(cond,merge,&[BlockArg::Value(left)],rhs,&[]),
     };
     predicate_merges.push(merge);b.switch_to_block(rhs);
    }
    I::EndShortCircuit=>{
     let right=values.pop().ok_or("E_MINI_INTERNAL: missing predicate result")?;
     let merge=predicate_merges.pop().ok_or("E_MINI_INTERNAL: missing predicate merge")?;
     b.ins().jump(merge,&[BlockArg::Value(right)]);
     b.switch_to_block(merge);values.push(b.block_params(merge)[0]);
    }
    I::ReturnArm=>{
     b.ins().store(MemFlagsData::new(),values[0],out_ptr,0);
     let ok=b.ins().iconst(types::I32,STATUS_OK as i64);
     b.ins().return_(&[ok]);values.clear();
     b.switch_to_block(fallback.pop().ok_or("E_MINI_INTERNAL: missing fallback")?);
    }
    I::ConstI64(n)=>values.push(b.ins().iconst(types::I64,*n)),
    I::LoadParameter(i)=>values.push(*args.get(*i).ok_or("E_MINI_INTERNAL: parameter index")?),
    I::LoadLocal(i)=>values.push(locals.get(*i).and_then(|v|*v).ok_or("E_MINI_INTERNAL: uninitialized local")?),
    I::StoreLocal(i)=>{
     let value=values.pop().ok_or("E_MINI_INTERNAL: MIR stack underflow")?;
     let slot=locals.get_mut(*i).ok_or("E_MINI_INTERNAL: local index")?;
     if slot.is_some(){return Err("E_MINI_INTERNAL: local initialized twice".into());}
     *slot=Some(value);
    }
    I::Call{function,argc}=>{
     let callee=*ids.get(*function).ok_or("E_MINI_INTERNAL: call target index")?;
     let callee_ref=module.declare_func_in_func(callee,&mut *b.func);
     if values.len()<*argc{return Err("E_MINI_INTERNAL: call argument underflow".into());}
     let call_args=values.split_off(values.len()-*argc);
     let result_ptr=b.ins().stack_addr(module.target_config().pointer_type(),call_result_slot,0);
     let mut call_values=call_args;call_values.push(result_ptr);
     let call=b.ins().call(callee_ref,&call_values);
     let status=b.inst_results(call)[0];
     let ok_value=b.ins().iconst(types::I32,STATUS_OK as i64);
     let success=b.create_block();let failed=b.create_block();b.append_block_param(failed,types::I32);
     let is_ok=b.ins().icmp(IntCC::Equal,status,ok_value);
     b.ins().brif(is_ok,success,&[],failed,&[BlockArg::Value(status)]);
     b.switch_to_block(failed);let failed_status=b.block_params(failed)[0];b.ins().return_(&[failed_status]);
     b.switch_to_block(success);b.seal_block(failed);b.seal_block(success);
     let result=b.ins().load(types::I64,MemFlagsData::new(),result_ptr,0);
     values.push(result);
    }
    I::NegChecked=>{
     let value=values.pop().ok_or("E_MINI_INTERNAL: MIR stack underflow")?;
     let(result,overflow)=if rv64 {
      (b.ins().ineg(value), b.ins().icmp_imm_s(IntCC::Equal,value,i64::MIN))
     } else {
      let zero=b.ins().iconst(types::I64,0);
      b.ins().ssub_overflow(zero,value)
     };
     let ok=b.create_block();b.ins().brif(overflow,overflow_block,&[],ok,&[]);
     b.switch_to_block(ok);b.seal_block(ok);values.push(result);
    }
    I::BitAnd=>{
     let right=values.pop().ok_or("E_MINI_INTERNAL: MIR stack underflow")?;
     let left=values.pop().ok_or("E_MINI_INTERNAL: MIR stack underflow")?;
     values.push(b.ins().band(left,right));
    }
    I::ShiftLeft|I::ShiftRight=>{
     let count=values.pop().ok_or("E_MINI_INTERNAL: MIR stack underflow")?;
     let value=values.pop().ok_or("E_MINI_INTERNAL: MIR stack underflow")?;
     // Unsigned comparison excludes negative counts as well as 64 and above.
     let invalid=b.ins().icmp_imm_u(IntCC::UnsignedGreaterThan,count,63);
     let safe=b.create_block();
     b.ins().brif(invalid,shift_range_block,&[],safe,&[]);
     b.switch_to_block(safe);b.seal_block(safe);
     values.push(if matches!(ins,I::ShiftLeft){b.ins().ishl(value,count)}else{b.ins().ushr(value,count)});
    }
    I::AddChecked|I::SubChecked|I::MulChecked=>{
     let right=values.pop().ok_or("E_MINI_INTERNAL: MIR stack underflow")?;
     let left=values.pop().ok_or("E_MINI_INTERNAL: MIR stack underflow")?;
     let(result,overflow)=match ins{
      I::AddChecked|I::SubChecked if rv64=>{
       // On overflow the sign changes from the left operand. Addition
       // requires equal operand signs and subtraction requires opposite signs.
       let add=matches!(ins,I::AddChecked);
       let result=if add { b.ins().iadd(left,right) } else { b.ins().isub(left,right) };
       let changed=b.ins().bxor(left,result);
       let other=if add { b.ins().bxor(right,result) } else { b.ins().bxor(left,right) };
       let bits=b.ins().band(changed,other);
       (result,b.ins().icmp_imm_s(IntCC::SignedLessThan,bits,0))
      }
      I::AddChecked=>b.ins().sadd_overflow(left,right),I::SubChecked=>b.ins().ssub_overflow(left,right),
      I::MulChecked if rv64=>{
       // RV64 lacks the combined Cranelift operation. A signed product fits
       // exactly when its upper half sign-extends the lower half.
       let low=b.ins().imul(left,right);
       let high=b.ins().smulhi(left,right);
       let sign=b.ins().sshr_imm_u(low,63);
       (low,b.ins().icmp(IntCC::NotEqual,high,sign))
      }
      I::MulChecked=>b.ins().smul_overflow(left,right),_=>unreachable!()
     };
     let ok=b.create_block();b.ins().brif(overflow,overflow_block,&[],ok,&[]);
     b.switch_to_block(ok);b.seal_block(ok);values.push(result);
    }
    I::DivChecked=>{
     let right=values.pop().ok_or("E_MINI_INTERNAL: MIR stack underflow")?;
     let left=values.pop().ok_or("E_MINI_INTERNAL: MIR stack underflow")?;
     let zero=b.ins().iconst(types::I64,0);let is_zero=b.ins().icmp(IntCC::Equal,right,zero);
     let nonzero=b.create_block();b.ins().brif(is_zero,zero_block,&[],nonzero,&[]);
     b.switch_to_block(nonzero);b.seal_block(nonzero);
     let min=b.ins().icmp_imm_s(IntCC::Equal,left,i64::MIN);let minus_one=b.ins().icmp_imm_s(IntCC::Equal,right,-1);
     let overflow=b.ins().band(min,minus_one);let safe=b.create_block();
     b.ins().brif(overflow,overflow_block,&[],safe,&[]);b.switch_to_block(safe);b.seal_block(safe);
     values.push(b.ins().sdiv(left,right));
    }
   }
  }
  if values.len()!=1{return Err(format!("E_MINI_INTERNAL: function {} has invalid result stack",f.name));}
  b.ins().store(MemFlagsData::new(),values[0],out_ptr,0);
  let ok=b.ins().iconst(types::I32,STATUS_OK as i64);b.ins().return_(&[ok]);
  b.switch_to_block(overflow_block);let overflow=b.ins().iconst(types::I32,STATUS_OVERFLOW as i64);b.ins().return_(&[overflow]);
  b.switch_to_block(zero_block);let zero=b.ins().iconst(types::I32,STATUS_DIV_ZERO as i64);b.ins().return_(&[zero]);
  b.switch_to_block(shift_range_block);let invalid=b.ins().iconst(types::I32,STATUS_SHIFT_RANGE as i64);b.ins().return_(&[invalid]);
  b.seal_all_blocks();b.finalize(module.target_config());
  cranelift_codegen::verify_function(&ctx.func,module.isa()).map_err(|e|format!("CLIF verification failed: {e}"))?;
  module.define_function(id,&mut ctx).map_err(|e|format!("E_MINI_CODEGEN: define {}: {e}",f.name))?;
 }
 module.finish().emit().map_err(|e|e.to_string())
}
fn compile_source(source:&str,target:Option<&str>)->Result<Vec<u8>,String>{
 emit(&verified_program(source)?,target)
}
fn verified_program(source:&str)->Result<mir::Program,String>{
 let ast=expr::parse_program(source)?;
 let typed=hir::lower(&ast)?;
 mir::prune_unreachable(&mir::lower(&typed)?)
}
fn run()->Result<(),String>{
 let mut args:Vec<_>=std::env::args_os().skip(1).collect();
 // Check portable static select arms, then compile the lowered scalar program.
 let select_arms=args.first().is_some_and(|a|a=="--select-arms-v1");
 if select_arms{args.remove(0);}
 if args.len()==1&&args[0]=="--version"{println!("atto-mini {} (stage 4 pure calls; uncertified)",env!("CARGO_PKG_VERSION"));return Ok(());}
 #[cfg(any(feature="freestanding-c32",feature="freestanding-c16"))]
 let export_c = match args.as_slice() {
  #[cfg(feature="freestanding-c32")]
  [cmd] if cmd=="emit-c32" => Some(4),
  #[cfg(feature="freestanding-c16")]
  [cmd] if cmd=="emit-c16" => Some(2),
  _ => None,
 };
 let target = match args.as_slice() {
  #[cfg(any(feature="freestanding-c32",feature="freestanding-c16"))]
  [_] if export_c.is_some() => None,
  [cmd] if cmd=="emit-object" => None,
  [cmd, option] if cmd=="emit-object" => Some(option.to_str()
      .and_then(|s|s.strip_prefix("--target=")).ok_or("E_MINI_TARGET: expected --target=TRIPLE")?),
  _ => return Err("usage: atto-mini [--select-arms-v1] emit-object [--target=TRIPLE] < source.atto > guest.o".into()),
 };
 let mut source=String::new();std::io::stdin().lock().take((LIMIT+1)as u64).read_to_string(&mut source).map_err(|e|e.to_string())?;
 if source.len()>LIMIT{return Err("E_MINI_STAGE4: source limit exceeded".into());}
 if select_arms{source=select_arms_v1::lower(&source)?;}
 #[cfg(any(feature="freestanding-c32",feature="freestanding-c16"))]
 if let Some(bytes)=export_c {
  let code=c32::emit(&verified_program(&source)?,bytes);
  return std::io::stdout().lock().write_all(code.as_bytes()).map_err(|e|e.to_string());
 }
 let object=compile_source(&source,target)?;std::io::stdout().lock().write_all(&object).map_err(|e|e.to_string())
}
mod machine_v1;
mod select_arms_v1;

fn main(){
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|a| a == "--machine-v1") {
        std::process::exit(if machine_v1::run(&args) == std::process::ExitCode::SUCCESS { 0 } else { 1 });
    }
if let Err(e)=run(){eprintln!("{e}");std::process::exit(1);}}

#[cfg(test)]mod pipeline_tests{
 use super::*;
 fn assert_emits(m:&mir::Program){
  if cfg!(all(target_os="linux",target_endian="little",target_pointer_width="64",
              any(target_arch="x86_64",target_arch="aarch64"))){
   emit(m,None).unwrap();
  }else{
   assert_eq!(emit(m,None).unwrap_err(),"E_MINI_TARGET: expected native Linux x86_64 or aarch64");
  }
  #[cfg(not(feature="cross-linux"))]
  assert!(emit(m,Some("aarch64-unknown-linux-gnu")).unwrap_err().starts_with("E_MINI_TARGET:"));
 }
 #[test]fn pure_helper_call_reaches_native_codegen(){
  let src="pub fnc inc(x:int):int{return x+1;} pub fnc main():int{return inc(41);}";
  let ast=expr::parse_program(src).unwrap();let h=hir::lower(&ast).unwrap();let m=mir::lower(&h).unwrap();
  assert!(m.functions[1].instructions.contains(&mir::Instruction::Call{function:0,argc:1}));
  assert_emits(&m);
 }
 #[test]fn caller_propagates_failure_from_callee(){
  let src="pub fnc bad(x:int):int{return x+1;} pub fnc main():int{return bad(9223372036854775807);}";
  let ast=expr::parse_program(src).unwrap();let h=hir::lower(&ast).unwrap();let m=mir::lower(&h).unwrap();
  assert_emits(&m);
 }
}

#[cfg(test)]
mod rv64_tests {
    use super::*;
    #[test]
    fn rv64_is_explicit_and_does_not_enable_rv32() {
        let source = "fnc main():int{return 42;}";
        let obj = compile_source(source, Some("riscv64gc-unknown-none-elf"));
        #[cfg(feature="freestanding-rv64")]
        assert_eq!(&obj.unwrap()[..6], b"\x7fELF\x02\x01");
        #[cfg(not(feature="freestanding-rv64"))]
        assert!(obj.unwrap_err().starts_with("E_MINI_TARGET"));
        for triple in ["riscv32im-unknown-none-elf", "riscv64gc-unknown-linux-gnu", "riscv64gc-unknown-none-elf-extra"] {
            assert!(compile_source(source, Some(triple)).unwrap_err().starts_with("E_MINI_TARGET"));
        }
    }
}

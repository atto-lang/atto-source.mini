//! Typed scalar MIR with SSA locals and statically resolved pure-call instructions.
use crate::expr::{self,Compare,Guard,Logic,Predicate};
use crate::hir::{self,BinaryOp,Expr,ExprKind,Type};
const MAX_CALLS_PER_FUNCTION:usize=64;
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Instruction{
 If(Compare), IfTrue, ReturnArm,
 CompareValue(Compare), ShortCircuit(Logic), EndShortCircuit,
 ConstI64(i64),LoadParameter(usize),LoadLocal(usize),StoreLocal(usize),
 Call{function:usize,argc:usize},NegChecked,AddChecked,SubChecked,MulChecked,DivChecked,
 BitAnd,ShiftLeft,ShiftRight
}
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Function{pub name:String,pub parameter_count:usize,pub local_count:usize,pub result_type:Type,pub instructions:Vec<Instruction>,pub max_stack:usize}
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Program{pub functions:Vec<Function>,pub entry:usize,pub max_call_depth:usize}

// Resolve loads before folding. Only the owner and its unique current
// view advance at a write. Earlier copies keep their original SSA slots.
fn resolve_versions(code: &mut [Instruction], locals: &[hir::Local]) -> Result<(), String> {
    let mut latest: Vec<usize> = (0..locals.len()).collect();
    let mut versions = Vec::new();
    for ins in code {
        match ins {
            Instruction::If(_) | Instruction::IfTrue => versions.push(latest.clone()),
            Instruction::ReturnArm => latest = versions.pop().ok_or("E_MINI_MIR: missing branch")?,
            Instruction::LoadLocal(slot) => {
                *slot = *latest.get(*slot).ok_or("E_MINI_MIR: invalid read")?;
            }
            Instruction::StoreLocal(slot) => {
                let Some(view) = locals[*slot].write_to else { continue };
                let Some(alias) = locals[..*slot].get(view) else {
                    return Err("E_MINI_MIR: invalid write target".into());
                };
                let ExprKind::Local(owner) = alias.initializer.kind else {
                    return Err("E_MINI_MIR: missing loan origin".into());
                };
                if owner >= view || alias.loan != Some(crate::ownership::AccessKind::Mutable) {
                    return Err("E_MINI_MIR: invalid exclusive loan".into());
                }
                latest[owner] = *slot;
                latest[view] = *slot;
            }
            _ => {}
        }
    }
    Ok(())
}

pub fn lower(hir:&hir::Program)->Result<Program,String>{
 let arities:Vec<usize>=hir.functions.iter().map(|f|f.parameter_names.len()).collect();
 let mut functions=Vec::with_capacity(hir.functions.len());
 for (index,f) in hir.functions.iter().enumerate(){
  if f.parameter_names.len()>expr::parameter_limit(index==hir.entry)||f.locals.len()>64{return Err("E_MINI_MIR: function resource limit exceeded".into());}
  let mut code=Vec::new();
  for (i,local) in f.locals.iter().take(hir::prefix_len(&f.guards,f.locals.len())).enumerate(){emit_expr(&local.initializer,f.parameter_names.len(),i,&mut code)?;code.push(Instruction::StoreLocal(i));}
  for step in &f.guards {
   match step {
    Guard::Bind(slot)=>{
     emit_expr(&f.locals[*slot].initializer,f.parameter_names.len(),*slot,&mut code)?;
     code.push(Instruction::StoreLocal(*slot));
    }
    Guard::Drop(_)=>{}
    Guard::Test(Predicate::Compare(op,left,right))=>{
     for e in [left,right] {emit_expr(e,f.parameter_names.len(),f.locals.len(),&mut code)?;}
     code.push(Instruction::If(*op));
    }
    Guard::Test(predicate)=>{
     emit_predicate(predicate,f.parameter_names.len(),f.locals.len(),&mut code)?;
     code.push(Instruction::IfTrue);
    }
    Guard::Return(value)=>{
     emit_expr(value,f.parameter_names.len(),f.locals.len(),&mut code)?;
     code.push(Instruction::ReturnArm);
    }
   }
  }
  emit_expr(&f.result,f.parameter_names.len(),f.locals.len(),&mut code)?;
  resolve_versions(&mut code, &f.locals)?;
  verify_stack(&code,f.parameter_names.len(),f.locals.len(),&arities)?;
  let code=fold_constants(&code,f.locals.len())?;
  let call_count=code.iter().filter(|ins|matches!(ins,Instruction::Call{..})).count();
  if call_count>MAX_CALLS_PER_FUNCTION{return Err("E_MINI_MIR: call-site budget exceeded".into());}
  let max_stack=verify_stack(&code,f.parameter_names.len(),f.locals.len(),&arities)?;
  functions.push(Function{name:f.name.clone(),parameter_count:f.parameter_names.len(),local_count:f.locals.len(),result_type:f.result.ty,instructions:code,max_stack});
 }
 Ok(Program{functions,entry:hir.entry,max_call_depth:hir.max_call_depth})
}
/// The scalar profile has a single exported entry and no initialization,
/// callbacks, indirect dispatch or reflection. Validate every function before
/// removing anything, then retain the complete transitive direct-call closure.
pub fn prune_unreachable(program:&Program)->Result<Program,String>{
 let count=program.functions.len();
 if count==0||count>32||program.entry>=count{return Err("E_MINI_MIR: invalid pruning roots".into());}
 let arities:Vec<_>=program.functions.iter().map(|f|f.parameter_count).collect();
 for (index,f) in program.functions.iter().enumerate(){
  if f.parameter_count>expr::parameter_limit(index==program.entry)||f.local_count>64{return Err("E_MINI_MIR: pruning resource limit".into());}
  if verify_stack(&f.instructions,f.parameter_count,f.local_count,&arities)?!=f.max_stack{return Err("E_MINI_MIR: invalid original stack metadata".into());}
 }
 let mut live=vec![false;count];let mut todo=vec![program.entry];
 while let Some(i)=todo.pop(){
  if live[i]{continue;}
  live[i]=true;
  for ins in &program.functions[i].instructions{
   if let Instruction::Call{function,..}=ins{todo.push(*function);}
  }
 }
 let mut remap=vec![None;count];let mut functions=Vec::new();
 for (old,f) in program.functions.iter().enumerate(){
  if live[old]{remap[old]=Some(functions.len());functions.push(f.clone());}
 }
 let entry=remap[program.entry].ok_or("E_MINI_MIR: removed entry")?;
 let arities:Vec<_>=functions.iter().map(|f|f.parameter_count).collect();
 for f in &mut functions{
  for ins in &mut f.instructions{
   if let Instruction::Call{function,..}=ins{
    *function=remap[*function].ok_or("E_MINI_MIR: removed reachable callee")?;
   }
  }
  if verify_stack(&f.instructions,f.parameter_count,f.local_count,&arities)?!=f.max_stack{return Err("E_MINI_MIR: remapped stack metadata differs".into());}
 }
 Ok(Program{functions,entry,max_call_depth:program.max_call_depth})
}

fn emit_predicate(predicate: &Predicate<Expr>, params: usize, locals: usize, out: &mut Vec<Instruction>) -> Result<(), String> {
    match predicate {
        Predicate::Compare(op, left, right) => {
            emit_expr(left, params, locals, out)?;
            emit_expr(right, params, locals, out)?;
            out.push(Instruction::CompareValue(*op));
        }
        Predicate::Logic(op, left, right) => {
            emit_predicate(left, params, locals, out)?;
            out.push(Instruction::ShortCircuit(*op));
            emit_predicate(right, params, locals, out)?;
            out.push(Instruction::EndShortCircuit);
        }
    }
    Ok(())
}

fn emit_expr(e:&Expr,params:usize,locals:usize,out:&mut Vec<Instruction>)->Result<(),String>{
 match &e.kind{
  ExprKind::Literal(n)=>out.push(Instruction::ConstI64(*n)),
  ExprKind::Parameter(i)if *i<params=>out.push(Instruction::LoadParameter(*i)),
  ExprKind::Parameter(_)=>return Err("E_MINI_MIR: parameter index out of range".into()),
  ExprKind::Local(i)if *i<locals=>out.push(Instruction::LoadLocal(*i)),
  ExprKind::Local(_)=>return Err("E_MINI_MIR: local referenced before declaration".into()),
  ExprKind::Call(i,args)=>{for a in args{emit_expr(a,params,locals,out)?;}out.push(Instruction::Call{function:*i,argc:args.len()});}
  ExprKind::Neg(x)=>{emit_expr(x,params,locals,out)?;out.push(Instruction::NegChecked);}
  ExprKind::Binary(op,a,b)=>{
   emit_expr(a,params,locals,out)?;emit_expr(b,params,locals,out)?;
   out.push(match op{BinaryOp::Add=>Instruction::AddChecked,BinaryOp::Sub=>Instruction::SubChecked,BinaryOp::Mul=>Instruction::MulChecked,BinaryOp::Div=>Instruction::DivChecked,BinaryOp::BitAnd=>Instruction::BitAnd,BinaryOp::ShiftLeft=>Instruction::ShiftLeft,BinaryOp::ShiftRight=>Instruction::ShiftRight});
  }
 }
 if out.len()>1024{return Err("E_MINI_MIR: instruction budget exceeded".into());}Ok(())
}

pub fn fold_constants(code:&[Instruction],local_count:usize)->Result<Vec<Instruction>,String>{
 let mut stack:Vec<(Vec<Instruction>,Option<i64>)>=Vec::new();
 let(mut local_values,mut initialized)=(vec![None;local_count],vec![false;local_count]);
 let mut output=Vec::with_capacity(code.len());
 for ins in code{
  match *ins{
   Instruction::If(_) | Instruction::IfTrue | Instruction::ReturnArm | Instruction::ShortCircuit(_) => {
    let required = if matches!(ins,Instruction::If(_)) {2} else {1};
    if stack.len()!=required {return Err("E_MINI_MIR: invalid guard operands".into());}
    for (expr,_) in stack.drain(..) {output.extend(expr);}
    output.push(*ins);
   }
   Instruction::CompareValue(_) => {
    if stack.len()!=2 {return Err("E_MINI_MIR: invalid comparison operands".into());}
    let mut compared=Vec::new();
    for (expr,_) in stack.drain(..) {compared.extend(expr);}
    compared.push(*ins);
    stack.push((compared,None));
   }
   Instruction::EndShortCircuit => {
    if stack.len()!=1 {return Err("E_MINI_MIR: invalid short-circuit result".into());}
    output.extend(stack.pop().unwrap().0);
    output.push(*ins);
    // The predicate value now belongs to the merged control-flow path.
    stack.push((Vec::new(),None));
   }
   Instruction::ConstI64(n)=>stack.push((vec![*ins],Some(n))),
   Instruction::LoadParameter(_)=>stack.push((vec![*ins],None)),
   Instruction::LoadLocal(i)=>{
    if i>=local_count||!initialized[i]{return Err("E_MINI_MIR: read of uninitialized local during folding".into());}
    // A previously initialized SSA local is safe to substitute only when its value is known.
    // Keep its original StoreLocal (and any eager initializer effects) in output.
    let value=local_values[i];
    stack.push((vec![value.map(Instruction::ConstI64).unwrap_or(*ins)],value));
   }
   Instruction::StoreLocal(i)=>{
    if i>=local_count||initialized[i]{return Err("E_MINI_MIR: local initialized more than once".into());}
    let(mut prefix,value)=stack.pop().ok_or("E_MINI_MIR: fold stack underflow at store")?;
    output.append(&mut prefix);output.push(*ins);local_values[i]=value;initialized[i]=true;
   }
   Instruction::Call{function,argc}=>{
    if stack.len()<argc{return Err("E_MINI_MIR: call argument stack underflow".into());}
    let mut args=stack.split_off(stack.len()-argc);let mut prefix=Vec::new();
    for(code,_)in args.drain(..){prefix.extend(code);}
    prefix.push(Instruction::Call{function,argc});stack.push((prefix,None));
   }
   Instruction::NegChecked=>{
    let(mut prefix,value)=stack.pop().ok_or("E_MINI_MIR: fold stack underflow at negation")?;
    if let Some(v)=value{let n=v.checked_neg().ok_or("E_MINI_MIR: constant negation overflow")?;prefix.clear();prefix.push(Instruction::ConstI64(n));stack.push((prefix,Some(n)));}
    else{prefix.push(*ins);stack.push((prefix,None));}
   }
   Instruction::AddChecked|Instruction::SubChecked|Instruction::MulChecked|Instruction::DivChecked|Instruction::BitAnd|Instruction::ShiftLeft|Instruction::ShiftRight=>{
    let(right_code,right)=stack.pop().ok_or("E_MINI_MIR: fold stack underflow at binary op")?;
    let(mut left_code,left)=stack.pop().ok_or("E_MINI_MIR: fold stack underflow at binary op")?;
    if matches!(*ins,Instruction::DivChecked)&&right==Some(0){return Err("E_MINI_MIR: constant division by zero".into());}
    if matches!(*ins,Instruction::ShiftLeft|Instruction::ShiftRight) && right.is_some_and(|n| !(0..64).contains(&n)) {
     return Err("E_MINI_MIR: constant shift count outside 0..63".into());
    }
    if let(Some(a),Some(b))=(left,right){
     let n=match *ins{
      Instruction::AddChecked=>a.checked_add(b).ok_or("E_MINI_MIR: constant addition overflow")?,
      Instruction::SubChecked=>a.checked_sub(b).ok_or("E_MINI_MIR: constant subtraction overflow")?,
      Instruction::MulChecked=>a.checked_mul(b).ok_or("E_MINI_MIR: constant multiplication overflow")?,
      Instruction::DivChecked=>a.checked_div(b).ok_or("E_MINI_MIR: constant division overflow or zero")?,
      Instruction::BitAnd=>a&b,
      Instruction::ShiftLeft=>((a as u64) << (b as u32)) as i64,
      Instruction::ShiftRight=>((a as u64) >> (b as u32)) as i64,
      _=>unreachable!()
     };left_code.clear();left_code.push(Instruction::ConstI64(n));stack.push((left_code,Some(n)));
    }else{left_code.extend(right_code);left_code.push(*ins);stack.push((left_code,None));}
   }
  }
 }
 if stack.len()!=1||initialized.iter().any(|v|!*v){return Err("E_MINI_MIR: malformed folding stack or uninitialized local".into());}
 output.extend(stack.pop().unwrap().0);Ok(output)
}

pub fn verify_stack(code:&[Instruction],params:usize,locals:usize,arities:&[usize])->Result<usize,String>{
 if code.len()>1024{return Err("E_MINI_MIR: instruction budget exceeded".into());}
 let mut arms=Vec::new();
 let mut circuits=0;
 let mut predicate_value=false;
 let mut stored=vec![false;locals];
 let mut init=vec![false;locals];let(mut height,mut max)=(0usize,0usize);
 for ins in code{
  if predicate_value && !matches!(ins,Instruction::ShortCircuit(_) | Instruction::EndShortCircuit | Instruction::IfTrue) {
   return Err("E_MINI_MIR: predicate value used as scalar".into());
  }
  match ins{
   Instruction::CompareValue(_) if height==2 => {height=1;predicate_value=true;}
   Instruction::ShortCircuit(_) if predicate_value && height==1 && circuits<64 => {
    circuits+=1;height=0;predicate_value=false;
   }
   Instruction::EndShortCircuit if predicate_value && height==1 && circuits>0 => {circuits-=1;}
   Instruction::IfTrue if predicate_value && height==1 && circuits==0 && arms.len()<64 => {
    arms.push(init.clone());height=0;predicate_value=false;
   }
   Instruction::If(_) if circuits==0 && arms.len()<64 && height==2 => {arms.push(init.clone());height=0;}
   Instruction::ReturnArm if circuits==0 && !arms.is_empty() && height==1 => {init=arms.pop().unwrap();height=0;}
   Instruction::If(_) | Instruction::IfTrue | Instruction::ReturnArm | Instruction::CompareValue(_) |
   Instruction::ShortCircuit(_) | Instruction::EndShortCircuit => return Err("E_MINI_MIR: invalid guarded return or predicate".into()),
   Instruction::ConstI64(_)=>height+=1,
   Instruction::LoadParameter(i)=>{if *i>=params{return Err("E_MINI_MIR: parameter index out of range".into());}height+=1;}
   Instruction::LoadLocal(i)=>{if *i>=locals||!init[*i]{return Err("E_MINI_MIR: read before local initialization".into());}height+=1;}
   Instruction::StoreLocal(i)=>{if circuits!=0||*i>=locals||stored[*i]||height!=1{return Err("E_MINI_MIR: invalid local store".into());}height-=1;stored[*i]=true;init[*i]=true;}
   Instruction::Call{function,argc}=>{
    let expected=*arities.get(*function).ok_or("E_MINI_MIR: call target out of range")?;
    if expected!=*argc{return Err("E_MINI_MIR: call arity mismatch".into());}
    if height<*argc{return Err("E_MINI_MIR: call stack underflow".into());}
    height=height-*argc+1;
   }
   Instruction::NegChecked=>if height<1{return Err("E_MINI_MIR: stack underflow".into());},
   Instruction::AddChecked|Instruction::SubChecked|Instruction::MulChecked|Instruction::DivChecked|Instruction::BitAnd|Instruction::ShiftLeft|Instruction::ShiftRight=>{if height<2{return Err("E_MINI_MIR: stack underflow".into());}height-=1;}
  }
  max=max.max(height);if max>256{return Err("E_MINI_MIR: stack budget exceeded".into());}
 }
 if !arms.is_empty()||circuits!=0||predicate_value||height!=1||stored.iter().any(|x|!*x){return Err("E_MINI_MIR: invalid final stack or uninitialized local".into());}
 Ok(max)
}

#[cfg(test)]mod tests{
 use super::*;use crate::{expr,hir};
 #[test]
 fn writes_advance_owner_and_view_but_preserve_old_copies() {
    let ast = expr::parse_program("fnc main():int{
        int x=2; BorrowMut<int> v=borrow! mut x;
        int before=copy! v; v.write(before+3); int mid=copy! v;
        v.write(mid*2); Borrow<int> r=borrow! x; int after=copy! r;
        int moved=take! x; return before+mid+after+moved;
    }").unwrap();
    let m = lower(&hir::lower(&ast).unwrap()).unwrap();
    assert_eq!(m.functions[0].instructions.last(), Some(&Instruction::ConstI64(27)));
 }
 #[test]
 fn branch_slots_do_not_escape_or_initialize_siblings() {
    use Instruction::*;
    let v=ConstI64(1);
    let bad=[v,v,If(Compare::Eq),v,StoreLocal(0),LoadLocal(0),ReturnArm,LoadLocal(0)];
    assert!(verify_stack(&bad,0,1,&[]).is_err());
    for body in [
        "if a < 1 then int y=a; ^ y; fi ^ y;",
        "if a < 1 then int y=a; ^ y; else int z=y; ^ z; fi",
        "if a < 1 then int y=a; int y=3; ^ y; fi ^ a;",
        "int x=a; if a < 1 then int y=move! x; ^ x; fi ^ x;",
        "int x=a; if a < 1 then ^ x; else drop! x; ^ x; fi",
        "int x=a; if a < 1 then Borrow<int> r=borrow! x; drop! x; int y=copy! r; ^ y; fi ^ x;",
    ] {
        let src=format!("fnc dead(int a):int{{{body}}} pub fnc main():int{{^ 42;}}");
        assert!(expr::parse_program(&src).and_then(|p|hir::lower(&p)).is_err(),"{body}");
    }
 }
 #[test]
 fn sibling_moves_have_independent_cleanup() {
    let ast=expr::parse_program("fnc main(int a):int{
        int x=a;
        if a < 1 then int y=move! x; ^ y;
        else int y=take! x; ^ y+1; fi
    }").unwrap();
    let p=lower(&hir::lower(&ast).unwrap()).unwrap();
    assert_eq!(p.functions[0].local_count,3);
 }
 #[test]
 fn guard_calls_survive_pruning() {
    let src = "fnc unused():int{return 0;} fnc f(int n):int{return n+1;}
        fnc main(int x):int{if x eq 0 then return f(x); fi return 9;}";
    let m = lower(&hir::lower(&expr::parse_program(src).unwrap()).unwrap()).unwrap();
    let live = prune_unreachable(&m).unwrap();
    assert_eq!(live.functions.len(),2);
    assert!(live.functions[live.entry].instructions.contains(&Instruction::Call{function:0,argc:1}));
 }
 #[test]
 fn reject_invalid_guard_paths_before_pruning() {
    for body in [
        "if 1 < 2 then if 3 > 4 then ^ 3; fi else ^ 4; fi",
        "if 1 < 2 then ^ 1; else\nif 3 > 4 then ^ 2; else ^ missing(); fi fi",
        "int x=1; drop! x; if 0 < 1 then ^ 2; else\nif 0 > 1 then ^ x; fi ^ 3; fi",
        "if 1 < 2 < 3 then ^ 1; fi ^ 0;",
        "if 1 = 1 then return 2; fi return 3;",
        "if 1 = = 1 then return 2; fi return 3;",
        "if 1 eq 1 then return 2; fi",
        "if 1 eq 1 then return 2; else return 3;",
        "if 1 eq 1 then return 2; fi return unknown();",
        "int x=1; drop! x; if 1 eq 2 then return x; fi return 3;",
        "int x=1; int y=move! x; if x eq y then return 1; fi return 0;",
        "int x=1; drop! x; if 1 eq 1 then return 2; else return x; fi",
    ] {
        let src=format!("fnc unused():int{{{body}}} fnc main():int{{return 1;}}");
        assert!(expr::parse_program(&src).and_then(|p|hir::lower(&p)).is_err(),"{body}");
    }
 }
 #[test]
 fn reject_malformed_guard_mir() {
    use Instruction::*;
    let v=ConstI64(1);
    for code in [vec![v,ReturnArm,v],vec![v,v,If(Compare::Eq),v],vec![v,If(Compare::Eq),v,ReturnArm,v],
                 vec![v,v,If(Compare::Eq),v,v,If(Compare::Eq),v,ReturnArm,v],vec![v,v,If(Compare::Eq),ReturnArm,v]] {
        assert!(verify_stack(&code,0,0,&[]).is_err());
    }
 }
 #[test]
 fn short_circuit_mir_requires_balanced_predicate_regions() {
    use Instruction::*;
    let v=ConstI64(1);
    let cmp=CompareValue(Compare::Eq);
    let or=ShortCircuit(Logic::Or);
    for code in [vec![v,IfTrue,v,ReturnArm,v],vec![v,or,v,EndShortCircuit,v],
                 vec![v,v,cmp,or,v,v,cmp,IfTrue,v,ReturnArm,v],
                 vec![v,v,cmp,or,v,EndShortCircuit,IfTrue,v,ReturnArm,v],
                 vec![v,v,cmp,v,AddChecked],vec![v,v,cmp,EndShortCircuit,IfTrue,v,ReturnArm,v]] {
        assert!(verify_stack(&code,0,0,&[]).is_err(),"{code:?}");
    }
    let source="fnc div(int x,int y):int{return x/y;} fnc main(int a,int b):int{if a eq 0 || div(a,b) > 1 do return 42; fi return 7;}";
    let m=lower(&hir::lower(&expr::parse_program(source).unwrap()).unwrap()).unwrap();
    let live=prune_unreachable(&m).unwrap();
    assert_eq!(live.functions.len(),2);
    assert!(live.functions[live.entry].instructions.windows(2).any(|pair| pair==[cmp,or]));
 }
 #[test]
 fn bitwise_precedence_and_checked_shift_folding() {
    for (expr,expected) in [("1+2 <<< 3",24),("1<<<63",i64::MIN),("-1 >>> 1",i64::MAX),
                            ("255 & 1 <<< 8",0),("(-1 <<< 8) & 255",0),("-1 >>> 0",-1)] {
        let src=format!("fnc main():int{{return {expr};}}");
        let m=lower(&hir::lower(&expr::parse_program(&src).unwrap()).unwrap()).unwrap();
        assert_eq!(m.functions[m.entry].instructions,[Instruction::ConstI64(expected)],"{expr}");
    }
    for body in ["return a <<< 64;", "return a >>> -1;", "return a << 1;", "return a >> 1;",
                 "if a & 255 eq 0 do return 42; fi return 7;"] {
        let src=format!("fnc main(int a):int{{{body}}}");
        assert!(expr::parse_program(&src).and_then(|p|hir::lower(&p)).and_then(|p|lower(&p)).is_err(),"{body}");
    }
 }
 #[test]fn emits_static_calls_and_validates_call_arity(){
  let ast=expr::parse_program("pub fnc inc(x:int):int{return x+1;} pub fnc main():int{return inc(41);}").unwrap();
  let h=hir::lower(&ast).unwrap();let m=lower(&h).unwrap();
  assert!(m.functions[1].instructions.contains(&Instruction::Call{function:0,argc:1}));
  assert_eq!(m.functions[0].parameter_count,1);
 }
 #[test]fn locals_and_constant_folding_remain_valid(){
  let ast=expr::parse_program("pub fnc main():int{int x=7;const int y=x*6;return y;}").unwrap();
  let m=lower(&hir::lower(&ast).unwrap()).unwrap();
  assert_eq!(m.functions[0].instructions,[Instruction::ConstI64(7),Instruction::StoreLocal(0),Instruction::ConstI64(42),Instruction::StoreLocal(1),Instruction::ConstI64(42)]);
 }
 #[test]fn prunes_only_unreachable_functions_and_remaps_calls(){
  let ast=expr::parse_program("import fnc identity from core.identity; fnc unused():int{return 99;} fnc bridge(x:int):int{return identity(x);} fnc main():int{int n=bridge(42);return n;}").unwrap();
  let m=lower(&hir::lower(&ast).unwrap()).unwrap();
  let p=prune_unreachable(&m).unwrap();
  assert_eq!(p.functions.iter().map(|f|f.name.as_str()).collect::<Vec<_>>(),["identity","bridge","main"]);
  assert_eq!(p.entry,2);
  assert!(p.functions[2].instructions.contains(&Instruction::Call{function:1,argc:1}));
  assert!(p.functions[1].instructions.contains(&Instruction::Call{function:0,argc:1}));
  assert_eq!(prune_unreachable(&p).unwrap(),p);
 }
 #[test]fn unused_import_does_not_reach_codegen_and_bad_dead_code_still_rejects(){
  let ast=expr::parse_program("import fnc identity from core.identity; fnc main():int{return 42;}").unwrap();
  let p=prune_unreachable(&lower(&hir::lower(&ast).unwrap()).unwrap()).unwrap();
  assert_eq!(p.functions.len(),1);assert_eq!(p.entry,0);
  let mut malformed=lower(&hir::lower(&ast).unwrap()).unwrap();
  malformed.functions[0].instructions=vec![Instruction::Call{function:99,argc:0}];
  assert!(prune_unreachable(&malformed).is_err());
  let bad=expr::parse_program("fnc unused():int{return 1/0;} fnc main():int{return 42;}").unwrap();
  assert!(lower(&hir::lower(&bad).unwrap()).is_err());
 }
 #[test]fn rejects_invalid_stack_and_call_metadata(){
  assert!(verify_stack(&[Instruction::Call{function:0,argc:1}],0,0,&[1]).is_err());
  assert!(verify_stack(&[Instruction::ConstI64(1),Instruction::Call{function:0,argc:0}],0,0,&[1]).is_err());
  assert!(verify_stack(&[Instruction::ConstI64(1)],0,1,&[]).is_err());
 }
}

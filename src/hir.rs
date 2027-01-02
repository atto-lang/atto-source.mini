//! Typed actor-free HIR with resolved pure-function call graph.
use crate::expr::{self, Guard, Expr as AstExpr, Op as AstOp};
#[derive(Debug,Clone,Copy,PartialEq,Eq)] pub enum Type{I64}
#[derive(Debug,Clone,Copy,PartialEq,Eq)] pub enum BinaryOp{Add,Sub,Mul,Div,BitAnd,ShiftLeft,ShiftRight}
#[derive(Debug,Clone,PartialEq,Eq)] pub enum ExprKind{
 Literal(i64),Parameter(usize),Local(usize),Call(usize,Vec<Expr>),Neg(Box<Expr>),Binary(BinaryOp,Box<Expr>,Box<Expr>)
}
#[derive(Debug,Clone,PartialEq,Eq)] pub struct Expr{pub ty:Type,pub kind:ExprKind}
#[derive(Debug,Clone,PartialEq,Eq)] pub struct Local{pub write_to:Option<usize>,pub loan:Option<crate::ownership::AccessKind>,pub transfer:bool,pub name:String,pub ty:Type,pub initializer:Expr,pub is_const:bool}
#[derive(Debug,Clone,PartialEq,Eq)] pub struct Function{
 pub guards:Vec<Guard<Expr>>,
 pub name:String,pub parameter_names:Vec<String>,pub locals:Vec<Local>,pub result:Expr
}
#[derive(Debug,Clone,PartialEq,Eq)] pub struct Program{pub functions:Vec<Function>,pub entry:usize,pub max_call_depth:usize}

pub fn lower(ast:&expr::Program)->Result<Program,String>{
 if ast.functions.is_empty()||ast.functions.len()>32||ast.entry>=ast.functions.len(){return Err("E_MINI_HIR: invalid function count".into());}
 let mut functions=Vec::with_capacity(ast.functions.len());
 for (index,function) in ast.functions.iter().enumerate(){
  if function.params.len()>expr::parameter_limit(index==ast.entry)||function.locals.len()>64{return Err("E_MINI_HIR: function resource limit exceeded".into());}
  let mut nodes=0usize;let mut locals=Vec::with_capacity(function.locals.len());
  for (i,local) in function.locals.iter().enumerate(){
   let initializer=lower_expr(&local.initializer,&function.params,i,&function.locals,ast)?;
   locals.push(Local{write_to:local.write_to,loan:local.loan,transfer:local.transfer,name:local.name.clone(),ty:Type::I64,initializer,is_const:local.is_const});
   nodes+=1;if nodes>512{return Err("E_MINI_HIR: node budget exceeded".into());}
  }
  let result=lower_expr(&function.result,&function.params,function.locals.len(),&function.locals,ast)?;
  let mut lower_guard = |e: &AstExpr| lower_expr(e,&function.params,function.locals.len(),&function.locals,ast);
  let mut guards = Vec::new();
  for step in &function.guards {
   guards.push(match step {
    Guard::Bind(i)=>Guard::Bind(*i),
    Guard::Drop(i)=>Guard::Drop(*i),
    Guard::Test(predicate)=>Guard::Test(predicate.try_map(&mut lower_guard)?),
    Guard::Return(v)=>Guard::Return(lower_guard(v)?),
   });
  }
  verify_lifetimes(&locals,&guards,&result,&function.drops)?;
  functions.push(Function{guards,name:function.name.clone(),parameter_names:function.params.clone(),locals,result});
 }
 let mut edges=vec![Vec::<usize>::new();functions.len()];
 for (i,f) in functions.iter().enumerate(){
  for local in &f.locals{collect_calls(&local.initializer,&mut edges[i]);}
  for step in &f.guards {
   match step {
    Guard::Bind(_) | Guard::Drop(_)=>{},
    Guard::Test(predicate)=>predicate.for_each_operand(&mut |e| collect_calls(e,&mut edges[i])),
    Guard::Return(v)=>collect_calls(v,&mut edges[i]),
   }
  }
  collect_calls(&f.result,&mut edges[i]);
 }
 let mut state=vec![0u8;functions.len()];
 let mut memo=vec![0usize;functions.len()];
 fn visit(i:usize,edges:&[Vec<usize>],state:&mut[u8],memo:&mut[usize])->Result<usize,String>{
  if state[i]==1{return Err(format!("E_MINI_HIR: recursive call cycle includes function index {i}"));}
  if state[i]==2{return Ok(memo[i]);}
  state[i]=1;let mut depth=1;
  for &j in &edges[i]{depth=depth.max(1+visit(j,edges,state,memo)?);}
  state[i]=2;memo[i]=depth;
  if depth>32{return Err("E_MINI_HIR: maximum pure-call depth exceeded".into());}
  Ok(depth)
 }
 for i in 0..functions.len(){visit(i,&edges,&mut state,&mut memo)?;}
 let max_call_depth=memo.iter().copied().max().unwrap_or(1);
 Ok(Program{functions,entry:ast.entry,max_call_depth})
}

fn collect_calls(e:&Expr,out:&mut Vec<usize>){
 match &e.kind{
  ExprKind::Call(i,args)=>{out.push(*i);for a in args{collect_calls(a,out)}},
  ExprKind::Neg(x)=>collect_calls(x,out),
  ExprKind::Binary(_,a,b)=>{collect_calls(a,out);collect_calls(b,out)},
  _=>{}
 }
}
fn lower_expr(ast:&AstExpr,params:&[String],visible_locals:usize,decls:&[expr::LocalDecl],program:&expr::Program)->Result<Expr,String>{
 fn go(ast:&AstExpr,params:&[String],visible:usize,decls:&[expr::LocalDecl],program:&expr::Program,depth:usize,nodes:&mut usize)->Result<Expr,String>{
  *nodes+=1;if *nodes>512||depth>64{return Err("E_MINI_HIR: expression budget exceeded".into());}
  let kind=match ast{
   AstExpr::Literal(n)=>ExprKind::Literal(*n),
   AstExpr::Param(i) if *i<params.len()=>ExprKind::Parameter(*i),
   AstExpr::Param(_)=>return Err("E_MINI_HIR: parameter index out of range".into()),
   AstExpr::Local(i) if *i<visible=>ExprKind::Local(*i),
   AstExpr::Local(_)=>return Err("E_MINI_HIR: local referenced before declaration".into()),
   AstExpr::Call(name,args)=>{
    let target=program.functions.iter().position(|f|f.name==*name).ok_or_else(||format!("E_MINI_HIR: unknown function {name}"))?;
    let expected=program.functions[target].params.len();
    if args.len()!=expected{return Err(format!("E_MINI_HIR: function {name} expects {expected} arguments, got {}",args.len()));}
    let mut lowered=Vec::with_capacity(args.len());
    for a in args{lowered.push(go(a,params,visible,decls,program,depth+1,nodes)?);}
    ExprKind::Call(target,lowered)
   }
   AstExpr::Neg(x)=>ExprKind::Neg(Box::new(go(x,params,visible,decls,program,depth+1,nodes)?)),
   AstExpr::Binary(op,a,b)=>{
    let op=match op{AstOp::Add=>BinaryOp::Add,AstOp::Sub=>BinaryOp::Sub,AstOp::Mul=>BinaryOp::Mul,AstOp::Div=>BinaryOp::Div,AstOp::BitAnd=>BinaryOp::BitAnd,AstOp::ShiftLeft=>BinaryOp::ShiftLeft,AstOp::ShiftRight=>BinaryOp::ShiftRight};
    ExprKind::Binary(op,Box::new(go(a,params,visible,decls,program,depth+1,nodes)?),Box::new(go(b,params,visible,decls,program,depth+1,nodes)?))
   }
  };let _=decls;Ok(Expr{ty:Type::I64,kind})
 }
 let mut nodes=0;go(ast,params,visible_locals,decls,program,0,&mut nodes)
}
#[cfg(test)] mod tests{
 use super::*;
 #[test]fn resolves_pure_calls_and_checks_arity(){
  let ast=expr::parse_program("pub fnc inc(x: int): int { return x+1; } pub fnc main(): int { return inc(41); }").unwrap();
  let p=lower(&ast).unwrap();assert_eq!(p.entry,1);
  assert!(matches!(p.functions[1].result.kind,ExprKind::Call(0,_)));
  let bad=expr::parse_program("fnc inc(x:int):int{return x;} fnc main():int{return inc();}").unwrap();
  assert!(lower(&bad).unwrap_err().contains("expects 1 arguments"));
 }
 #[test]fn rejects_recursive_and_unknown_call_graphs(){
  let ast=expr::parse_program("fnc f():int{return g();} fnc g():int{return f();} fnc main():int{return f();}").unwrap();
  assert!(lower(&ast).unwrap_err().contains("recursive call cycle"));
  let ast=expr::parse_program("fnc main():int{return absent();}").unwrap();
  assert!(lower(&ast).unwrap_err().contains("unknown function"));
 }
 #[test]fn validates_typed_locals_and_constants(){
  let ast=expr::parse_program("pub fnc main(): int { int x=7; const int y=x*6; return y; }").unwrap();
  let p=lower(&ast).unwrap();assert_eq!(p.functions[0].locals.len(),2);
  let ast=expr::parse_program("pub fnc main(int p): int { const int x=p; return x; }").unwrap();
  assert!(lower(&ast).is_ok());
 }
}


// Verify every function before reachability pruning or constant folding.
// Scalar copies are independent. A logical drop has no runtime destructor.
pub fn prefix_len(guards: &[Guard<Expr>], count: usize) -> usize {
    guards.iter().find_map(|g| match g { Guard::Bind(i)=>Some(*i), _=>None }).unwrap_or(count)
}

fn verify_lifetimes(locals: &[Local], guards: &[Guard<Expr>], result: &Expr, drops: &[(usize, usize)]) -> Result<(), String> {
    use crate::ownership::{finish_scope, Operation};
    fn reads(expr: &Expr, events: &mut Vec<Operation>) {
        match &expr.kind {
            ExprKind::Local(i) => events.push(Operation::Read { owner: *i }),
            ExprKind::Call(_, args) => { for arg in args { reads(arg, events); } }
            ExprKind::Neg(x) => reads(x, events),
            ExprKind::Binary(_, a, b) => { reads(a, events); reads(b, events); }
            ExprKind::Literal(_) | ExprKind::Parameter(_) => {}
        }
    }
    // Prepare each initializer separately, then place it on its execution path.
    let mut initializers = Vec::new();
    let mut events = Vec::new();
    let mut pending = drops.iter().copied().peekable();
    for (owner, local) in locals.iter().enumerate() {
        let first = events.len();
        if let Some(loan) = local.write_to {
            let Some(view) = locals.get(..owner).and_then(|prior| prior.get(loan)) else {
                return Err("E_MINI_OWNERSHIP: unknown view".into());
            };
            let (Some(crate::ownership::AccessKind::Mutable), ExprKind::Local(source)) =
                (view.loan, &view.initializer.kind) else {
                return Err("E_MINI_OWNERSHIP: write requires an exclusive view".into());
            };
            reads(&local.initializer, &mut events);
            events.push(Operation::WriteThrough { owner: *source, loan });
        } else if let Some(kind) = local.loan {
            let ExprKind::Local(source) = local.initializer.kind else {
                return Err("E_MINI_OWNERSHIP: expected local owner".into());
            };
            if source >= owner || locals[source].loan.is_some() ||
                (kind == crate::ownership::AccessKind::Mutable && locals[source].is_const) {
                return Err("E_MINI_OWNERSHIP: invalid loan source".into());
            }
            events.push(Operation::Borrow { owner: source, loan: owner, kind });
        } else if local.transfer {
            let ExprKind::Local(from) = local.initializer.kind else {
                return Err("E_MINI_OWNERSHIP: transfer requires a local".into());
            };
            if from >= owner { return Err("E_MINI_OWNERSHIP: premature transfer".into()); }
            events.push(Operation::Move { from, to: owner });
        } else {
            // The only admitted view use is a whole copy! initializer.
            if let ExprKind::Local(slot) = local.initializer.kind
                && locals[slot].loan.is_some()
                && let ExprKind::Local(source) = locals[slot].initializer.kind
            {
                events.push(Operation::ReadThrough { owner: source, loan: slot });
            } else {
                reads(&local.initializer, &mut events);
            }
            events.push(Operation::Create { owner });
        }
        while let Some((boundary, slot)) = pending.peek().copied() {
            if boundary != owner + 1 { break; }
            if slot >= boundary { return Err("E_MINI_OWNERSHIP: premature drop".into()); }
            events.push(Operation::Drop { owner: slot });
            pending.next();
        }
        initializers.push(first..events.len());
    }
    if pending.next().is_some() { return Err("E_MINI_OWNERSHIP: invalid drop order".into()); }
    use crate::ownership::flow::{check, Block, Exit};
    let prefix = prefix_len(guards,locals.len());
    let all = events;
    let mut events = all[..initializers.get(prefix).map_or(all.len(), |r| r.start)].to_vec();
    let mut ranges: Vec<(std::ops::Range<usize>,Exit)> = Vec::new();
    let mut start = 0;
    let mut pending: Vec<usize> = Vec::new();
    let mut exits = 1;
    for step in guards {
        let i = ranges.len();
        let exit = match step {
            Guard::Bind(slot) => {
                events.extend_from_slice(&all[initializers[*slot].clone()]);
                continue;
            }
            Guard::Drop(owner) => {
                events.push(Operation::Drop {owner:*owner});
                continue;
            }
            Guard::Test(predicate) => {
                // A condition can only read scalar locals and call pure functions.
                // Validate every potential read against the incoming ownership state.
                predicate.for_each_operand(&mut |e| reads(e, &mut events));
                pending.push(i);
                Exit::Branch(i+1,usize::MAX)
            }
            Guard::Return(value) => {
                reads(value,&mut events);
                let test = pending.pop().ok_or("E_MINI_HIR: missing guard")?;
                ranges[test].1 = Exit::Branch(test+1,i+1);
                exits += 1;
                Exit::Return
            }
        };
        ranges.push((start..events.len(),exit));
        start = events.len();
    }
    if !pending.is_empty() {return Err("E_MINI_HIR: missing guard arm".into());}
    reads(result, &mut events);
    ranges.push((start..events.len(),Exit::Return));
    let blocks: Vec<_> = ranges.into_iter().map(|(range,exit)| Block {
        events: &events[range], exit
    }).collect();
    let paths = check(&blocks)?;
    // The return tree has no joins. Check each exit against an independent
    // straight-line plan containing only events executed along that path.
    if paths.len()!=exits {return Err("E_MINI_OWNERSHIP: missing exit".into());}
    let mut work = vec![(0,Vec::new())];
    while let Some((i,mut path))=work.pop() {
        path.extend_from_slice(blocks[i].events);
        match blocks[i].exit {
            Exit::Branch(a,b) => {
                work.push((a,path.clone()));
                work.push((b,path));
            }
            Exit::Return => {
                let explicit=path.iter().filter(|op| matches!(op,Operation::Drop{..})).count();
                let linear=finish_scope(&path)?;
                let mut implicit=linear.iter().filter_map(|op| match op {
                    Operation::Drop{owner}=>Some(*owner), _=>None
                }).skip(explicit);
                if !paths.iter().any(|p| p.block==i && implicit.by_ref().eq(p.owners.iter().copied())) {
                    return Err("E_MINI_OWNERSHIP: cleanup plans disagree".into());
                }
            }
            _ => return Err("E_MINI_OWNERSHIP: invalid return tree".into()),
        }
    }
    Ok(())
}

#[cfg(test)]
mod lifetime_tests {
    use super::*;
    fn check(body: &str) -> Result<Program, String> {
        let src = format!("fnc id(int x):int{{return x;}} fnc unused(int p):int{{{body}}} fnc main():int{{return 42;}}");
        lower(&expr::parse_program(&src)?)
    }
    #[test]
    fn copies_survive_and_drops_follow_declaration_order() {
        check("const int x=p; int y=x; drop! x; int z=y; drop! z; drop! y; return p;").unwrap();
        check("int drop=1; drop! drop; return 0;").unwrap();
    }
    #[test]
    fn rejects_invalid_lifetimes_even_in_dead_code() {
        for body in [
            "int x=1; drop! x; return x;",
            "int x=1; drop! x; int y=id(-(x*0)); return y;",
            "int x=1; drop! x; drop! x; return 0;",
            "drop! x; int x=1; return 0;",
            "drop! p; return 0;",
        ] {
            assert!(check(body).unwrap_err().starts_with("E_MINI_OWNERSHIP"), "{body}");
        }
    }
    #[test]
    fn only_standalone_drop_is_admitted() {
        for bad in ["drop ! x;", "drop!x;", "drop!! x;", "drop! (x);", "drop! x+1;", "int y=drop! x;"] {
            assert!(check(&format!("int x=1; {bad} return 0;")).is_err(), "{bad}");
        }
    }
}

#[cfg(test)]
mod transfer_tests {
    use super::*;
    fn check(body: &str) -> Result<Program, String> {
        let src = format!("fnc unused(int p):int{{int x=p; {body}}} fnc main():int{{return 0;}}");
        lower(&expr::parse_program(&src)?)
    }
    #[test]
    fn earlier_copies_and_transfer_chain_survive() {
        check("int a=x; int b=copy! x; int c=take! x; int d=move! c; return a+b+d;").unwrap();
        check("int take=x; int copy=move! take; drop! copy; return x;").unwrap();
    }
    #[test]
    fn moved_sources_are_unavailable_before_pruning() {
        for body in [
            "int y=take! x; return x;",
            "int y=move! x; int z=take! x; return y;",
            "int y=take! x; drop! x; return y;",
            "int y=move! x; int z=copy! x; return z;",
            "drop! x; int z=take! x; return z;",
            "int y=take! p; return y;",
        ] { assert!(check(body).unwrap_err().starts_with("E_MINI_OWNERSHIP"), "{body}"); }
    }
    #[test]
    fn malformed_or_unsupported_operands_are_rejected() {
        for bad in ["take!x","take ! x","move!! x","copy!! x","take! (x)","move! x+1","copy! 1","rt take x"] {
            assert!(check(&format!("int y={bad}; return y;")).is_err(), "{bad}");
        }
    }
}

#[cfg(test)]
mod scalar_loans {
    use super::*;

    fn check(body: &str) -> Result<Program, String> {
        let src = format!("fnc dead(int p):int{{{body}}} fnc main():int{{return 42;}}");
        lower(&expr::parse_program(&src)?)
    }

    #[test]
    fn last_copy_releases_exclusive_and_shared_views() {
        check("int x=p; Borrow<int> a=borrow! x; Borrow<int> b=borrow! x;
               int y=copy! a; int z=copy! b; BorrowMut<int> c=borrow! mut x;
               int w=copy! c; int t=move! x; return y+z+w+t;").unwrap();
        check("const int x=p; const Borrow<int> a=borrow! x; int y=copy! a;
               drop! x; return y;").unwrap();
    }

    #[test]
    fn loans_reject_conflicts_before_dead_code_pruning() {
        for body in [
            "int x=p; Borrow<int> a=borrow! x; drop! x; int y=copy! a; return y;",
            "int x=p; Borrow<int> a=borrow! x; int t=take! x; int y=copy! a; return y;",
            "int x=p; BorrowMut<int> a=borrow! mut x; int t=x; int y=copy! a; return y;",
            "int x=p; Borrow<int> a=borrow! x; BorrowMut<int> b=borrow! mut x; int y=copy! a; return y;",
            "int x=p; BorrowMut<int> a=borrow! mut x; BorrowMut<int> b=borrow! mut x; int y=copy! a; return y;",
            "int x=p; BorrowMut<int> a=borrow! mut x; Borrow<int> b=borrow! x; int y=copy! a; return y;",
            "const int x=p; BorrowMut<int> a=borrow! mut x; return 0;",
            "int x=p; drop! x; Borrow<int> a=borrow! x; return 0;",
            "int x=p; Borrow<int> a=borrow! x; return a;",
            "int x=p; Borrow<int> a=borrow! x; int y=take! a; return y;",
            "int x=p; Borrow<int> a=borrow! x; drop! a; return 0;",
        ] {
            assert!(check(body).unwrap_err().starts_with("E_MINI_OWNERSHIP:"), "{body}");
        }
    }

    #[test]
    fn write_needs_live_exclusive_access_including_rhs() {
        for body in [
            "int x=p; x.write(2);",
            "int x=p; Borrow<int> v=borrow! x; v.write(2);",
            "int x=p; BorrowMut<int> v=borrow! mut x; v.write(x+1);",
            "int x=p; BorrowMut<int> v=borrow! mut x; drop! x; v.write(1);",
            "int x=p; BorrowMut<int> v=borrow! mut x; int y=take! x; v.write(1);",
            "int x=p; BorrowMut<int> v=borrow! mut x; v.write(1); int y=x; v.write(2);",
        ] {
            assert!(check(&format!("{body} return 0;")).unwrap_err()
                .starts_with("E_MINI_OWNERSHIP:"), "{body}");
        }
    }

    #[test]
    fn reject_wrong_loan_type_or_spelling() {
        for init in ["Borrow<int> a=borrow! mut x", "BorrowMut<int> a=borrow! x",
                     "Borrow<int> a=borrow!x", "int a=borrow! x", "Borrow<int> a=x"] {
            assert!(check(&format!("int x=p; {init}; return 0;")).is_err());
        }
    }
}

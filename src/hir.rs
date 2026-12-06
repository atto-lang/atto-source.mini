//! Typed actor-free HIR with resolved pure-function call graph.
use crate::expr::{self, Expr as AstExpr, Op as AstOp};
#[derive(Debug,Clone,Copy,PartialEq,Eq)] pub enum Type{I64}
#[derive(Debug,Clone,Copy,PartialEq,Eq)] pub enum BinaryOp{Add,Sub,Mul,Div}
#[derive(Debug,Clone,PartialEq,Eq)] pub enum ExprKind{
 Literal(i64),Parameter(usize),Local(usize),Call(usize,Vec<Expr>),Neg(Box<Expr>),Binary(BinaryOp,Box<Expr>,Box<Expr>)
}
#[derive(Debug,Clone,PartialEq,Eq)] pub struct Expr{pub ty:Type,pub kind:ExprKind}
#[derive(Debug,Clone,PartialEq,Eq)] pub struct Local{pub name:String,pub ty:Type,pub initializer:Expr,pub is_const:bool}
#[derive(Debug,Clone,PartialEq,Eq)] pub struct Function{
 pub name:String,pub parameter_names:Vec<String>,pub locals:Vec<Local>,pub result:Expr
}
#[derive(Debug,Clone,PartialEq,Eq)] pub struct Program{pub functions:Vec<Function>,pub entry:usize,pub max_call_depth:usize}

pub fn lower(ast:&expr::Program)->Result<Program,String>{
 if ast.functions.is_empty()||ast.functions.len()>32{return Err("E_MINI_HIR: invalid function count".into());}
 let mut functions=Vec::with_capacity(ast.functions.len());
 for function in &ast.functions{
  if function.params.len()>4||function.locals.len()>64{return Err("E_MINI_HIR: function resource limit exceeded".into());}
  let mut nodes=0usize;let mut locals=Vec::with_capacity(function.locals.len());
  let mut constants:Vec<Option<i64>>=Vec::with_capacity(function.locals.len());
  for (i,local) in function.locals.iter().enumerate(){
   let initializer=lower_expr(&local.initializer,&function.params,i,&function.locals,ast)?;
   let value=eval_constant(&local.initializer,&constants);
   if local.is_const&&value.is_none(){return Err(format!("E_MINI_HIR: const local {} requires a compile-time constant",local.name));}
   constants.push(value);
   locals.push(Local{name:local.name.clone(),ty:Type::I64,initializer,is_const:local.is_const});
   nodes+=1;if nodes>512{return Err("E_MINI_HIR: node budget exceeded".into());}
  }
  let result=lower_expr(&function.result,&function.params,function.locals.len(),&function.locals,ast)?;
  functions.push(Function{name:function.name.clone(),parameter_names:function.params.clone(),locals,result});
 }
 let mut edges=vec![Vec::<usize>::new();functions.len()];
 for (i,f) in functions.iter().enumerate(){
  for local in &f.locals{collect_calls(&local.initializer,&mut edges[i]);}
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
    let op=match op{AstOp::Add=>BinaryOp::Add,AstOp::Sub=>BinaryOp::Sub,AstOp::Mul=>BinaryOp::Mul,AstOp::Div=>BinaryOp::Div};
    ExprKind::Binary(op,Box::new(go(a,params,visible,decls,program,depth+1,nodes)?),Box::new(go(b,params,visible,decls,program,depth+1,nodes)?))
   }
  };let _=decls;Ok(Expr{ty:Type::I64,kind})
 }
 let mut nodes=0;go(ast,params,visible_locals,decls,program,0,&mut nodes)
}
fn eval_constant(ast:&AstExpr,locals:&[Option<i64>])->Option<i64>{
 match ast{
  AstExpr::Literal(n)=>Some(*n),AstExpr::Param(_)|AstExpr::Call(_,_)=>None,
  AstExpr::Local(i)=>locals.get(*i).copied().flatten(),
  AstExpr::Neg(x)=>eval_constant(x,locals)?.checked_neg(),
  AstExpr::Binary(op,a,b)=>{
   let(l,r)=(eval_constant(a,locals)?,eval_constant(b,locals)?);
   match op{AstOp::Add=>l.checked_add(r),AstOp::Sub=>l.checked_sub(r),AstOp::Mul=>l.checked_mul(r),AstOp::Div if r!=0=>l.checked_div(r),AstOp::Div=>None}
  }
 }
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
  assert!(lower(&ast).unwrap_err().contains("compile-time constant"));
 }
}

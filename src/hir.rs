//! Typed actor-free scalar HIR with ordered single-assignment locals.
use crate::expr::{self, Expr as AstExpr, Op as AstOp};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type { I64 }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp { Add, Sub, Mul, Div }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprKind {
    Literal(i64),
    Parameter(usize),
    Local(usize),
    Neg(Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expr { pub ty: Type, pub kind: ExprKind }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Local {
    pub name: String,
    pub ty: Type,
    pub initializer: Expr,
    pub is_const: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub parameter_names: Vec<String>,
    pub locals: Vec<Local>,
    pub result: Expr,
}

pub fn lower(ast: &expr::Program) -> Result<Program, String> {
    if ast.params.len() > 4 { return Err("E_MINI_HIR: parameter limit exceeded".into()); }
    if ast.locals.len() > 64 { return Err("E_MINI_HIR: local limit exceeded".into()); }
    let mut nodes = 0usize;
    let mut locals = Vec::with_capacity(ast.locals.len());
    let mut known_constants: Vec<Option<i64>> = Vec::with_capacity(ast.locals.len());
    for (index, local) in ast.locals.iter().enumerate() {
        let initializer = lower_expr(&local.initializer, ast.params.len(), index, 0, &mut nodes)?;
        let constant_value = eval_constant(&local.initializer, &known_constants);
        if local.is_const && constant_value.is_none() {
            return Err(format!("E_MINI_HIR: const local {} requires a compile-time constant", local.name));
        }
        known_constants.push(constant_value);
        locals.push(Local { name: local.name.clone(), ty: Type::I64, initializer, is_const: local.is_const });
    }
    let result = lower_expr(&ast.result, ast.params.len(), locals.len(), 0, &mut nodes)?;
    Ok(Program { parameter_names: ast.params.clone(), locals, result })
}

fn eval_constant(ast: &AstExpr, locals: &[Option<i64>]) -> Option<i64> {
    match ast {
        AstExpr::Literal(n) => Some(*n),
        AstExpr::Param(_) => None,
        AstExpr::Local(i) => locals.get(*i).copied().flatten(),
        AstExpr::Neg(x) => eval_constant(x, locals)?.checked_neg(),
        AstExpr::Binary(op, a, b) => {
            let left = eval_constant(a, locals)?;
            let right = eval_constant(b, locals)?;
            match op {
                AstOp::Add => left.checked_add(right),
                AstOp::Sub => left.checked_sub(right),
                AstOp::Mul => left.checked_mul(right),
                AstOp::Div if right != 0 => left.checked_div(right),
                AstOp::Div => None,
            }
        }
    }
}

fn lower_expr(ast: &AstExpr, params: usize, visible_locals: usize, depth: usize, nodes: &mut usize) -> Result<Expr, String> {
    *nodes += 1;
    if *nodes > 512 { return Err("E_MINI_HIR: node budget exceeded".into()); }
    if depth > 64 { return Err("E_MINI_HIR: depth budget exceeded".into()); }
    let kind = match ast {
        AstExpr::Literal(n) => ExprKind::Literal(*n),
        AstExpr::Param(i) if *i < params => ExprKind::Parameter(*i),
        AstExpr::Param(_) => return Err("E_MINI_HIR: parameter index out of range".into()),
        AstExpr::Local(i) if *i < visible_locals => ExprKind::Local(*i),
        AstExpr::Local(_) => return Err("E_MINI_HIR: local referenced before declaration".into()),
        AstExpr::Neg(x) => ExprKind::Neg(Box::new(lower_expr(x, params, visible_locals, depth+1, nodes)?)),
        AstExpr::Binary(op, a, b) => {
            let op = match op { AstOp::Add=>BinaryOp::Add, AstOp::Sub=>BinaryOp::Sub, AstOp::Mul=>BinaryOp::Mul, AstOp::Div=>BinaryOp::Div };
            ExprKind::Binary(op,
                Box::new(lower_expr(a, params, visible_locals, depth+1, nodes)?),
                Box::new(lower_expr(b, params, visible_locals, depth+1, nodes)?))
        }
    };
    Ok(Expr { ty: Type::I64, kind })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lowers_ordered_locals_to_typed_hir() {
        let ast = expr::parse_program("pub fnc main(): int { int x = 7; const int y = x * 6; return y; }").unwrap();
        let hir = lower(&ast).unwrap();
        assert_eq!(hir.locals.len(), 2);
        assert_eq!(hir.locals[0].ty, Type::I64);
        assert!(hir.locals[1].is_const);
        assert!(matches!(hir.result.kind, ExprKind::Local(1)));
    }
    #[test]
    fn const_locals_reject_runtime_dependent_initializers() {
        let ast = expr::parse_program("pub fnc main(int p): int { const int x = p; return x; }").unwrap();
        assert!(lower(&ast).unwrap_err().contains("compile-time constant"));
    }
    #[test]
    fn rejects_forged_parameter_and_local_indices() {
        let forged = expr::Program { params: vec!["a".into()], locals: vec![], result: AstExpr::Param(1) };
        assert!(lower(&forged).unwrap_err().contains("parameter index"));
        let forged = expr::Program { params: vec![], locals: vec![], result: AstExpr::Local(0) };
        assert!(lower(&forged).unwrap_err().contains("local referenced"));
    }
}

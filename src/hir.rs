//! Typed, actor-free scalar HIR. This boundary is independent of Cranelift.
use crate::expr::{self, Expr as AstExpr, Op as AstOp};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type { I64 }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp { Add, Sub, Mul, Div, Rem }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprKind {
    Literal(i64),
    Parameter(usize),
    Neg(Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expr {
    pub ty: Type,
    pub kind: ExprKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub parameter_names: Vec<String>,
    pub result: Expr,
}

pub fn lower(ast: &expr::Program) -> Result<Program, String> {
    if ast.params.len() > 4 {
        return Err("E_MINI_HIR: parameter limit exceeded".into());
    }
    let mut nodes = 0usize;
    let result = lower_expr(&ast.result, ast.params.len(), 0, &mut nodes)?;
    Ok(Program { parameter_names: ast.params.clone(), result })
}

fn lower_expr(ast: &AstExpr, params: usize, depth: usize, nodes: &mut usize) -> Result<Expr, String> {
    *nodes += 1;
    if *nodes > 512 { return Err("E_MINI_HIR: node budget exceeded".into()); }
    if depth > 64 { return Err("E_MINI_HIR: depth budget exceeded".into()); }
    let kind = match ast {
        AstExpr::Literal(n) => ExprKind::Literal(*n),
        AstExpr::Param(i) if *i < params => ExprKind::Parameter(*i),
        AstExpr::Param(_) => return Err("E_MINI_HIR: parameter index out of range".into()),
        AstExpr::Neg(x) => ExprKind::Neg(Box::new(lower_expr(x, params, depth + 1, nodes)?)),
        AstExpr::Binary(op, a, b) => {
            let op = match op {
                AstOp::Add => BinaryOp::Add,
                AstOp::Sub => BinaryOp::Sub,
                AstOp::Mul => BinaryOp::Mul,
                AstOp::Div => BinaryOp::Div,
                AstOp::Rem => BinaryOp::Rem,
            };
            ExprKind::Binary(
                op,
                Box::new(lower_expr(a, params, depth + 1, nodes)?),
                Box::new(lower_expr(b, params, depth + 1, nodes)?),
            )
        }
    };
    Ok(Expr { ty: Type::I64, kind })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ast_becomes_typed_i64_hir() {
        let ast = expr::parse_program("fnc main(a:int,b:int)->int{return a+b*2;}").unwrap();
        let hir = lower(&ast).unwrap();
        assert_eq!(hir.parameter_names, ["a", "b"]);
        assert_eq!(hir.result.ty, Type::I64);
        assert!(matches!(hir.result.kind, ExprKind::Binary(BinaryOp::Add, _, _)));
    }
    #[test]
    fn rejects_forged_parameter_indices_and_budgets() {
        let forged = expr::Program { params: vec!["a".into()], result: AstExpr::Param(1) };
        assert!(lower(&forged).unwrap_err().contains("index out of range"));
        let too_many = expr::Program { params: vec!["a".into(); 5], result: AstExpr::Literal(0) };
        assert!(lower(&too_many).unwrap_err().contains("parameter limit"));
    }
}

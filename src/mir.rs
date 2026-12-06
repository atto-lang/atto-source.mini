//! Stack-based, typed scalar MIR. Operands are explicit and evaluation order is preserved.
use crate::hir::{self, BinaryOp, Expr, ExprKind, Type};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Instruction {
    ConstI64(i64),
    LoadParameter(usize),
    NegChecked,
    AddChecked,
    SubChecked,
    MulChecked,
    DivChecked,
    RemChecked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub parameter_count: usize,
    pub result_type: Type,
    pub instructions: Vec<Instruction>,
    pub max_stack: usize,
}

pub fn lower(hir: &hir::Program) -> Result<Program, String> {
    if hir.parameter_names.len() > 4 {
        return Err("E_MINI_MIR: parameter limit exceeded".into());
    }
    let mut instructions = Vec::new();
    emit_expr(&hir.result, hir.parameter_names.len(), &mut instructions)?;
    let max_stack = verify_stack(&instructions, hir.parameter_names.len())?;
    Ok(Program {
        parameter_count: hir.parameter_names.len(),
        result_type: hir.result.ty,
        instructions,
        max_stack,
    })
}

fn emit_expr(e: &Expr, params: usize, out: &mut Vec<Instruction>) -> Result<(), String> {
    match &e.kind {
        ExprKind::Literal(n) => out.push(Instruction::ConstI64(*n)),
        ExprKind::Parameter(i) if *i < params => out.push(Instruction::LoadParameter(*i)),
        ExprKind::Parameter(_) => return Err("E_MINI_MIR: parameter index out of range".into()),
        ExprKind::Neg(x) => {
            emit_expr(x, params, out)?;
            out.push(Instruction::NegChecked);
        }
        ExprKind::Binary(op, a, b) => {
            emit_expr(a, params, out)?;
            emit_expr(b, params, out)?;
            out.push(match op {
                BinaryOp::Add => Instruction::AddChecked,
                BinaryOp::Sub => Instruction::SubChecked,
                BinaryOp::Mul => Instruction::MulChecked,
                BinaryOp::Div => Instruction::DivChecked,
                BinaryOp::Rem => Instruction::RemChecked,
            });
        }
    }
    if out.len() > 1024 { return Err("E_MINI_MIR: instruction budget exceeded".into()); }
    Ok(())
}

/// Validate stack effects independently of the frontend and return maximum depth.
pub fn verify_stack(code: &[Instruction], params: usize) -> Result<usize, String> {
    if code.len() > 1024 { return Err("E_MINI_MIR: instruction budget exceeded".into()); }
    let (mut height, mut max_height) = (0usize, 0usize);
    for ins in code {
        match ins {
            Instruction::ConstI64(_) => height += 1,
            Instruction::LoadParameter(i) => {
                if *i >= params { return Err("E_MINI_MIR: parameter index out of range".into()); }
                height += 1;
            }
            Instruction::NegChecked => {
                if height < 1 { return Err("E_MINI_MIR: stack underflow".into()); }
            }
            Instruction::AddChecked | Instruction::SubChecked | Instruction::MulChecked
            | Instruction::DivChecked | Instruction::RemChecked => {
                if height < 2 { return Err("E_MINI_MIR: stack underflow".into()); }
                height -= 1;
            }
        }
        max_height = max_height.max(height);
        if max_height > 256 { return Err("E_MINI_MIR: stack budget exceeded".into()); }
    }
    if height != 1 { return Err("E_MINI_MIR: program must leave exactly one result".into()); }
    Ok(max_height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr;
    #[test]
    fn lowers_to_postorder_mir_and_verifies_stack() {
        let ast = expr::parse_program("fnc main(a:int,b:int)->int{return a+b*2;}").unwrap();
        let hir = hir::lower(&ast).unwrap();
        let mir = lower(&hir).unwrap();
        assert_eq!(mir.instructions, [
            Instruction::LoadParameter(0),
            Instruction::LoadParameter(1),
            Instruction::ConstI64(2),
            Instruction::MulChecked,
            Instruction::AddChecked,
        ]);
        assert_eq!(mir.max_stack, 3);
        assert_eq!(verify_stack(&mir.instructions, 2), Ok(3));
    }
    #[test]
    fn rejects_malformed_stack_programs() {
        assert!(verify_stack(&[Instruction::AddChecked], 0).is_err());
        assert!(verify_stack(&[Instruction::LoadParameter(0)], 0).is_err());
        assert!(verify_stack(&[], 0).is_err());
        assert!(verify_stack(&[Instruction::ConstI64(1), Instruction::ConstI64(2)], 0).is_err());
    }
}

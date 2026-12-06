//! Stack-based typed MIR. Local slots are immutable SSA handles, not heap allocations.
use crate::hir::{self, BinaryOp, Expr, ExprKind, Type};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Instruction {
    ConstI64(i64),
    LoadParameter(usize),
    LoadLocal(usize),
    StoreLocal(usize),
    NegChecked,
    AddChecked,
    SubChecked,
    MulChecked,
    DivChecked,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub parameter_count: usize,
    pub local_count: usize,
    pub result_type: Type,
    pub instructions: Vec<Instruction>,
    pub max_stack: usize,
}

pub fn lower(hir: &hir::Program) -> Result<Program, String> {
    if hir.parameter_names.len() > 4 { return Err("E_MINI_MIR: parameter limit exceeded".into()); }
    if hir.locals.len() > 64 { return Err("E_MINI_MIR: local limit exceeded".into()); }
    let mut instructions = Vec::new();
    for (index, local) in hir.locals.iter().enumerate() {
        emit_expr(&local.initializer, hir.parameter_names.len(), index, &mut instructions)?;
        instructions.push(Instruction::StoreLocal(index));
    }
    emit_expr(&hir.result, hir.parameter_names.len(), hir.locals.len(), &mut instructions)?;
    let instructions = fold_constants(&instructions, hir.locals.len())?;
    let max_stack = verify_stack(&instructions, hir.parameter_names.len(), hir.locals.len())?;
    Ok(Program {
        parameter_count: hir.parameter_names.len(),
        local_count: hir.locals.len(),
        result_type: hir.result.ty,
        instructions,
        max_stack,
    })
}

fn emit_expr(e: &Expr, params: usize, locals: usize, out: &mut Vec<Instruction>) -> Result<(), String> {
    match &e.kind {
        ExprKind::Literal(n) => out.push(Instruction::ConstI64(*n)),
        ExprKind::Parameter(i) if *i < params => out.push(Instruction::LoadParameter(*i)),
        ExprKind::Parameter(_) => return Err("E_MINI_MIR: parameter index out of range".into()),
        ExprKind::Local(i) if *i < locals => out.push(Instruction::LoadLocal(*i)),
        ExprKind::Local(_) => return Err("E_MINI_MIR: local referenced before declaration".into()),
        ExprKind::Neg(x) => { emit_expr(x, params, locals, out)?; out.push(Instruction::NegChecked); }
        ExprKind::Binary(op, a, b) => {
            emit_expr(a, params, locals, out)?;
            emit_expr(b, params, locals, out)?;
            out.push(match op {
                BinaryOp::Add=>Instruction::AddChecked, BinaryOp::Sub=>Instruction::SubChecked,
                BinaryOp::Mul=>Instruction::MulChecked, BinaryOp::Div=>Instruction::DivChecked,
            });
        }
    }
    if out.len()>1024 { return Err("E_MINI_MIR: instruction budget exceeded".into()); }
    Ok(())
}

/// Fold literal-only subexpressions without erasing local initialization or dynamic order.
pub fn fold_constants(code: &[Instruction], local_count: usize) -> Result<Vec<Instruction>, String> {
    let mut stack: Vec<(Vec<Instruction>, Option<i64>)> = Vec::new();
    let mut local_values = vec![None; local_count];
    let mut local_initialized = vec![false; local_count];
    let mut output = Vec::with_capacity(code.len());

    for instruction in code {
        match *instruction {
            Instruction::ConstI64(value) => stack.push((vec![*instruction], Some(value))),
            Instruction::LoadParameter(_) => stack.push((vec![*instruction], None)),
            Instruction::LoadLocal(index) => {
                if index >= local_count || !local_initialized[index] {
                    return Err("E_MINI_MIR: read of uninitialized local during folding".into());
                }
                stack.push((vec![*instruction], local_values[index]));
            }
            Instruction::StoreLocal(index) => {
                if index >= local_count || local_initialized[index] {
                    return Err("E_MINI_MIR: local initialized more than once or index invalid".into());
                }
                let (mut prefix, value) = stack.pop()
                    .ok_or("E_MINI_MIR: fold stack underflow at local store")?;
                // Emit the initializer's evaluation followed by its one-time store.
                output.append(&mut prefix);
                output.push(Instruction::StoreLocal(index));
                local_values[index] = value;
                local_initialized[index] = true;
            }
            Instruction::NegChecked => {
                let (mut prefix, value) = stack.pop()
                    .ok_or("E_MINI_MIR: fold stack underflow at negation")?;
                if let Some(value) = value {
                    let folded = value.checked_neg()
                        .ok_or("E_MINI_MIR: constant negation overflow")?;
                    prefix.clear();
                    prefix.push(Instruction::ConstI64(folded));
                    stack.push((prefix, Some(folded)));
                } else {
                    prefix.push(Instruction::NegChecked);
                    stack.push((prefix, None));
                }
            }
            Instruction::AddChecked | Instruction::SubChecked
            | Instruction::MulChecked | Instruction::DivChecked => {
                let (right_code, right) = stack.pop()
                    .ok_or("E_MINI_MIR: fold stack underflow at binary op")?;
                let (mut left_code, left) = stack.pop()
                    .ok_or("E_MINI_MIR: fold stack underflow at binary op")?;
                if matches!(*instruction, Instruction::DivChecked) && right == Some(0) {
                    return Err("E_MINI_MIR: constant division by zero".into());
                }
                if let (Some(a), Some(b)) = (left, right) {
                    let folded = match *instruction {
                        Instruction::AddChecked => a.checked_add(b)
                            .ok_or("E_MINI_MIR: constant addition overflow")?,
                        Instruction::SubChecked => a.checked_sub(b)
                            .ok_or("E_MINI_MIR: constant subtraction overflow")?,
                        Instruction::MulChecked => a.checked_mul(b)
                            .ok_or("E_MINI_MIR: constant multiplication overflow")?,
                        Instruction::DivChecked if b == 0 =>
                            return Err("E_MINI_MIR: constant division by zero".into()),
                        Instruction::DivChecked => a.checked_div(b)
                            .ok_or("E_MINI_MIR: constant division overflow")?,
                        _ => unreachable!(),
                    };
                    left_code.clear();
                    left_code.push(Instruction::ConstI64(folded));
                    stack.push((left_code, Some(folded)));
                } else {
                    left_code.extend(right_code);
                    left_code.push(*instruction);
                    stack.push((left_code, None));
                }
            }
        }
    }

    if stack.len() != 1 || local_initialized.iter().any(|ready| !ready) {
        return Err("E_MINI_MIR: malformed folding stack or uninitialized local".into());
    }
    output.extend(stack.pop().unwrap().0);
    Ok(output)
}

pub fn verify_stack(code: &[Instruction], params: usize, locals: usize) -> Result<usize, String> {
    if code.len()>1024 { return Err("E_MINI_MIR: instruction budget exceeded".into()); }
    let mut initialized=vec![false;locals];
    let (mut height,mut max_height)=(0usize,0usize);
    for ins in code {
        match ins {
            Instruction::ConstI64(_)=>height+=1,
            Instruction::LoadParameter(i)=>{if *i>=params{return Err("E_MINI_MIR: parameter index out of range".into());}height+=1;}
            Instruction::LoadLocal(i)=>{
                if *i>=locals || !initialized[*i] { return Err("E_MINI_MIR: read of uninitialized local".into()); }
                height+=1;
            }
            Instruction::StoreLocal(i)=>{
                if *i>=locals || initialized[*i] { return Err("E_MINI_MIR: local initialized more than once or index invalid".into()); }
                if height<1{return Err("E_MINI_MIR: stack underflow".into());}
                height-=1; initialized[*i]=true;
            }
            Instruction::NegChecked=>{if height<1{return Err("E_MINI_MIR: stack underflow".into());}}
            Instruction::AddChecked|Instruction::SubChecked|Instruction::MulChecked|Instruction::DivChecked=>{
                if height<2{return Err("E_MINI_MIR: stack underflow".into());} height-=1;
            }
        }
        max_height=max_height.max(height);
        if max_height>256{return Err("E_MINI_MIR: stack budget exceeded".into());}
    }
    if height!=1 || initialized.iter().any(|ready| !ready) { return Err("E_MINI_MIR: invalid final stack or uninitialized local".into()); }
    Ok(max_height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr;

    #[test]
    fn lowers_ordered_locals_and_verifies_ssa_slots() {
        let ast=expr::parse_program("pub fnc main(): int { int x = 7; const int y = x * 6; return y; }").unwrap();
        let typed=hir::lower(&ast).unwrap();
        let mir=lower(&typed).unwrap();
        assert_eq!(mir.instructions,[
            Instruction::ConstI64(7),Instruction::StoreLocal(0),
            Instruction::LoadLocal(0),Instruction::ConstI64(6),Instruction::MulChecked,Instruction::StoreLocal(1),
            Instruction::LoadLocal(1)
        ]);
        assert_eq!(verify_stack(&mir.instructions,0,2),Ok(2));
    }

    #[test]
    fn folds_across_local_initializers_without_corrupting_stack() {
        let ast=expr::parse_program("pub fnc main(): int { int x = 7; const int y = x * 6; return y; }").unwrap();
        let typed=hir::lower(&ast).unwrap();
        let p=lower(&typed).unwrap();
        assert_eq!(p.instructions, [
            Instruction::ConstI64(7), Instruction::StoreLocal(0),
            Instruction::LoadLocal(0), Instruction::ConstI64(6),
            Instruction::MulChecked, Instruction::StoreLocal(1),
            Instruction::LoadLocal(1)
        ]);
        assert_eq!(verify_stack(&p.instructions,0,2),Ok(1));
    }

    #[test]
    fn rejects_invalid_local_lifetimes() {
        assert!(verify_stack(&[Instruction::LoadLocal(0),Instruction::ConstI64(1)],0,1).is_err());
        assert!(verify_stack(&[Instruction::ConstI64(1),Instruction::StoreLocal(0),Instruction::ConstI64(2),Instruction::StoreLocal(0),Instruction::ConstI64(3)],0,1).is_err());
        assert!(verify_stack(&[Instruction::ConstI64(1)],0,1).is_err());
    }

    #[test]
    fn constant_overflow_is_rejected_before_codegen() {
        for source in [
            "pub fnc main(): int { return 9223372036854775807 + 1; }",
            "pub fnc main(): int { return -9223372036854775808 - 1; }",
            "pub fnc main(): int { return 3037000500 * 3037000500; }",
        ] {
            let ast=expr::parse_program(source).unwrap();
            let typed=hir::lower(&ast).unwrap();
            assert!(lower(&typed).is_err(), "{source}");
        }
    }
}

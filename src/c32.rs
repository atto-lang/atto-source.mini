//! Freestanding C for 16- or 32-bit data pointers. Only verified scalar MIR enters here.
use crate::mir::{Instruction as I, Program};
use std::fmt::Write;

fn name(i: usize, entry: usize) -> String {
    if i == entry {
        "atto_mini_eval".into()
    } else {
        format!("atto_mini_fn_{i}_scalar")
    }
}

// Bias unsigned bit patterns into signed order for ordered comparisons.
fn comparison(op: crate::expr::Compare) -> &'static str {
    use crate::expr::Compare;
    match op {
        Compare::Eq => "s[0]==s[1]",
        Compare::Ne => "s[0]!=s[1]",
        Compare::Lt => "(s[0]^SIGN)<(s[1]^SIGN)",
        Compare::Le => "(s[0]^SIGN)<=(s[1]^SIGN)",
        Compare::Gt => "(s[0]^SIGN)>(s[1]^SIGN)",
        Compare::Ge => "(s[0]^SIGN)>=(s[1]^SIGN)",
    }
}

pub fn emit(p: &Program, bytes: u8) -> String {
    let mut code = format!("#define MINI_ABI_BYTES {bytes}\n");
    code.push_str(include_str!("c32.h"));
    for prototypes in [true, false] {
        for (i, f) in p.functions.iter().enumerate() {
            let symbol = name(i, p.entry);
            if i != p.entry {
                code.push_str("static ");
            }
            write!(code, "int {symbol}(const word *args, word *out)").unwrap();
            if prototypes {
                code.push_str(";\n");
                continue;
            }
            writeln!(code, " {{\n word s[{}];", f.max_stack).unwrap();
            let mut top = 0;
            for &ins in &f.instructions {
                match ins {
                    I::If(op) => {
                        writeln!(code, " if ({}) {{", comparison(op)).unwrap();
                        top = 0;
                        continue;
                    }
                    I::IfTrue => {
                        code.push_str(" if (s[0]!=0) {\n");
                        top = 0;
                        continue;
                    }
                    I::CompareValue(op) => {
                        writeln!(code, " s[0]=({});", comparison(op)).unwrap();
                        top = 1;
                        continue;
                    }
                    I::ShortCircuit(op) => {
                        code.push_str(match op {
                            crate::expr::Logic::And => " if (s[0]!=0) {\n",
                            crate::expr::Logic::Or => " if (s[0]==0) {\n",
                        });
                        top = 0;
                        continue;
                    }
                    I::EndShortCircuit => {
                        code.push_str(" }\n");
                        debug_assert_eq!(top, 1);
                        continue;
                    }
                    I::ReturnArm => {
                        code.push_str(" *out=s[0]; return 0; }\n");
                        top = 0;
                        continue;
                    }
                    I::StoreLocal(slot) => {
                        top -= 1;
                        writeln!(code, " word l{slot}=s[{top}]; (void)l{slot};").unwrap();
                        continue;
                    }
                    I::ConstI64(n) => writeln!(code, " s[{top}]=0x{:016x}ULL;", n as u64),
                    I::LoadParameter(n) => writeln!(code, " s[{top}]=args[{n}];"),
                    I::LoadLocal(n) => writeln!(code, " s[{top}]=l{n};"),
                    I::Call {function,argc} => {
                        top -= argc;
                        let callee = name(function, p.entry);
                        writeln!(code, " {{ word v; int e={callee}(s+{top},&v); if(e) return e; s[{top}]=v; }}")
                    }
                    I::NegChecked => {
                        top -= 1;
                        writeln!(code," if(s[{top}]==SIGN) return 1;\n s[{top}]=-s[{top}];")
                    }
                    I::BitAnd => {
                        top -= 2;
                        writeln!(code, " s[{top}]&=s[{}];", top+1)
                    }
                    I::ShiftLeft | I::ShiftRight => {
                        top -= 2;
                        let count = top+1;
                        let op = if ins == I::ShiftLeft { "shift_left" } else { "shift_right" };
                        writeln!(code, " if(s[{count}]>63ULL) return 3;\n s[{top}]={op}(s[{top}],(unsigned)s[{count}]);")
                    }
                    op => {
                        top -= 2;
                        let helper = match op {
                            I::AddChecked => "add",
                            I::SubChecked => "sub",
                            I::MulChecked => "mul",
                            I::DivChecked => "divide",
                            _ => unreachable!(),
                        };
                        writeln!(code," {{ int e={helper}(s[{top}],s[{}],s+{top}); if(e) return e; }}",top+1)
                    }
                }.unwrap();
                top += 1;
            }
            debug_assert_eq!(top, 1);
            code.push_str(" *out=s[0]; return 0;\n}\n");
        }
    }
    code
}

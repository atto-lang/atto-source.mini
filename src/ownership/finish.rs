use super::{verify, Operation, MAX_LOANS, MAX_OPERATIONS, MAX_OWNERS};

/// Complete one straight-line, non-escaping scope. Loan IDs are unique within
/// the input. Explicitly delimited loan streams use verify() instead.
pub fn finish_scope(events: &[Operation]) -> Result<Vec<Operation>, String> {
    use Operation::*;
    if events.len() > MAX_OPERATIONS {
        return Err("E_MINI_OWNERSHIP: operation budget exceeded".into());
    }
    let mut last = [None; MAX_LOANS];
    for (index, &op) in events.iter().enumerate() {
        let loan = match op {
            Borrow { loan, .. } | ReadThrough { loan, .. } | WriteThrough { loan, .. } => loan,
            EndBorrow { .. } => {
                return Err("E_MINI_OWNERSHIP: explicit end in inferred scope".into())
            }
            _ => continue,
        };
        let slot = last.get_mut(loan).ok_or("E_MINI_OWNERSHIP: invalid loan")?;
        if matches!(op, Borrow { .. }) && slot.is_some() {
            return Err("E_MINI_OWNERSHIP: reused loan ID or use before borrow".into());
        }
        *slot = Some(index);
    }
    let mut plan = Vec::with_capacity(events.len());
    let mut order = Vec::new();
    let mut live = [false; MAX_OWNERS];
    for (index, &op) in events.iter().enumerate() {
        plan.push(op);
        match op {
            Borrow { loan, .. } | ReadThrough { loan, .. } | WriteThrough { loan, .. } => {
                if last[loan] == Some(index) {
                    plan.push(EndBorrow { loan });
                }
            }
            Create { owner } | Move { to: owner, .. } => {
                if let Move { from, .. } = op {
                    *live
                        .get_mut(from)
                        .ok_or("E_MINI_OWNERSHIP: invalid source")? = false;
                }
                *live
                    .get_mut(owner)
                    .ok_or("E_MINI_OWNERSHIP: invalid owner")? = true;
                order.push(owner);
            }
            Drop { owner } => {
                *live
                    .get_mut(owner)
                    .ok_or("E_MINI_OWNERSHIP: invalid drop")? = false;
            }
            _ => {}
        }
    }
    for owner in order.into_iter().rev() {
        if live[owner] {
            plan.push(Drop { owner });
        }
    }
    verify(&plan)?;
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::super::AccessKind::{Mutable, Shared};
    use super::{finish_scope, Operation::*};

    #[test]
    fn last_use_restores_owner_and_cleanup_follows_acquisition() {
        let plan = finish_scope(&[
            Create { owner: 5 },
            Create { owner: 2 },
            Borrow {
                owner: 5,
                loan: 1,
                kind: Mutable,
            },
            WriteThrough { owner: 5, loan: 1 },
            ReadThrough { owner: 5, loan: 1 },
            Move { from: 5, to: 0 },
            Create { owner: 3 },
            Drop { owner: 3 },
        ])
        .unwrap();
        assert_eq!(plan[5], EndBorrow { loan: 1 });
        assert_eq!(&plan[9..], &[Drop { owner: 0 }, Drop { owner: 2 }]);
    }

    #[test]
    fn shared_loans_overlap_until_final_read() {
        let mut events = vec![
            Create { owner: 0 },
            Borrow {
                owner: 0,
                loan: 0,
                kind: Shared,
            },
            Borrow {
                owner: 0,
                loan: 1,
                kind: Shared,
            },
            ReadThrough { owner: 0, loan: 1 },
            ReadThrough { owner: 0, loan: 0 },
        ];
        let plan = finish_scope(&events).unwrap();
        assert_eq!(plan[4], EndBorrow { loan: 1 });
        assert_eq!(plan[6], EndBorrow { loan: 0 });
        for op in [
            Drop { owner: 0 },
            Move { from: 0, to: 1 },
            Write { owner: 0 },
            Borrow {
                owner: 0,
                loan: 2,
                kind: Mutable,
            },
        ] {
            events.insert(4, op);
            assert!(finish_scope(&events).is_err());
            events.remove(4);
        }
    }

    #[test]
    fn invalid_and_unused_loans() {
        let create = Create { owner: 0 };
        let loan = Borrow {
            owner: 0,
            loan: 0,
            kind: Mutable,
        };
        assert_eq!(
            finish_scope(&[create, loan, Read { owner: 0 }]).unwrap()[2],
            EndBorrow { loan: 0 }
        );
        assert!(finish_scope(&[create, loan, loan]).is_err());
        assert!(finish_scope(&[
            create,
            loan,
            Read { owner: 0 },
            ReadThrough { owner: 0, loan: 0 }
        ])
        .is_err());
        assert!(finish_scope(&[create, ReadThrough { owner: 0, loan: 0 }, loan]).is_err());
        assert!(finish_scope(&[create, Drop { owner: usize::MAX }]).is_err());
        assert!(finish_scope(&[
            create,
            Borrow {
                owner: 0,
                loan: usize::MAX,
                kind: Shared
            }
        ])
        .is_err());
    }
}

//! Bounded ownership/loan ledger used by the Mini HIR/MIR verifier.
//! Scalar source is straight-line. The graph checker also handles branches and loops.
pub mod flow;
mod finish;
pub use finish::finish_scope;
pub const MAX_OWNERS: usize = 64;
pub const MAX_LOANS: usize = 128;
pub const MAX_OPERATIONS: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccessKind { Shared, Mutable }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Create { owner: usize },
    Read { owner: usize },
    Write { owner: usize },
    Move { from: usize, to: usize },
    Borrow { owner: usize, loan: usize, kind: AccessKind },
    ReadThrough { owner: usize, loan: usize },
    WriteThrough { owner: usize, loan: usize },
    EndBorrow { loan: usize },
    Drop { owner: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum OwnerState { Available, Moved, Dropped }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Loan { owner: usize, kind: AccessKind }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    pub operations_checked: usize,
    pub owners_checked: usize,
    pub max_active_loans: usize,
}

fn owner_state(owners: &[Option<OwnerState>], id: usize) -> Result<OwnerState, String> {
    owners.get(id).copied().flatten()
        .ok_or_else(|| format!("E_MINI_OWNERSHIP: owner {id} does not exist"))
}

fn active_loans(loans: &[Option<Loan>], owner: usize) -> (usize, bool) {
    let mut shared = 0;
    let mut mutable = false;
    for loan in loans.iter().flatten().filter(|loan| loan.owner == owner) {
        match loan.kind {
            AccessKind::Shared => shared += 1,
            AccessKind::Mutable => mutable = true,
        }
    }
    (shared, mutable)
}

/// Validate a straight-line ownership event stream.
///
/// This verifies move state, exclusive mutable loans, shared-loan coexistence,
/// access permissions, and destruction. It does not yet infer regions,
/// references, or control-flow joins from source programs.
pub fn verify(operations: &[Operation]) -> Result<Report, String> {
    if operations.len() > MAX_OPERATIONS {
        return Err("E_MINI_OWNERSHIP: operation budget exceeded".into());
    }
    let mut state = Ledger::default();
    let mut max_active = 0;
    for &operation in operations {
        state.apply(operation)?;
        max_active = max_active.max(state.loans.iter().flatten().count());
    }
    Ok(Report {
        operations_checked: operations.len(),
        owners_checked: state.owners.iter().flatten().count(),
        max_active_loans: max_active,
    })
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Ledger {
    owners: Vec<Option<OwnerState>>,
    loans: Vec<Option<Loan>>,
}

impl Default for Ledger {
    fn default() -> Self {
        Self { owners: vec![None; MAX_OWNERS], loans: vec![None; MAX_LOANS] }
    }
}

impl Ledger {
    fn apply(&mut self, operation: Operation) -> Result<(), String> {
        let Self { owners, loans } = self;
        match operation {
            Operation::Create { owner } => {
                let slot = owners.get_mut(owner)
                    .ok_or("E_MINI_OWNERSHIP: owner budget exceeded")?;
                if slot.is_some() {
                    return Err(format!("E_MINI_OWNERSHIP: owner {owner} created twice"));
                }
                *slot = Some(OwnerState::Available);
            }
            Operation::Read { owner } => {
                if owner_state(owners, owner)? != OwnerState::Available {
                    return Err(format!("E_MINI_OWNERSHIP: read after move/drop of owner {owner}"));
                }
                if active_loans(loans, owner).1 {
                    return Err(format!("E_MINI_OWNERSHIP: direct read conflicts with mutable loan of owner {owner}"));
                }
            }
            Operation::Write { owner } => {
                if owner_state(owners, owner)? != OwnerState::Available {
                    return Err(format!("E_MINI_OWNERSHIP: write after move/drop of owner {owner}"));
                }
                let (shared, mutable) = active_loans(loans, owner);
                if shared != 0 || mutable {
                    return Err(format!("E_MINI_OWNERSHIP: direct write conflicts with active loan of owner {owner}"));
                }
            }
            Operation::Move { from, to } => {
                if from == to {
                    return Err("E_MINI_OWNERSHIP: self move is not permitted".into());
                }
                if owner_state(owners, from)? != OwnerState::Available {
                    return Err(format!("E_MINI_OWNERSHIP: move from unavailable owner {from}"));
                }
                if owners.get(to).ok_or("E_MINI_OWNERSHIP: destination owner budget exceeded")?.is_some() {
                    return Err(format!("E_MINI_OWNERSHIP: move destination {to} already exists"));
                }
                let (shared, mutable) = active_loans(loans, from);
                if shared != 0 || mutable {
                    return Err(format!("E_MINI_OWNERSHIP: cannot move owner {from} while borrowed"));
                }
                owners[from] = Some(OwnerState::Moved);
                owners[to] = Some(OwnerState::Available);
            }
            Operation::Borrow { owner, loan, kind } => {
                if owner_state(owners, owner)? != OwnerState::Available {
                    return Err(format!("E_MINI_OWNERSHIP: borrow of unavailable owner {owner}"));
                }
                let slot_index = loan;
                let (shared, mutable) = active_loans(loans, owner);
                let slot = loans.get(slot_index)
                    .ok_or("E_MINI_OWNERSHIP: loan budget exceeded")?;
                if slot.is_some() {
                    return Err(format!("E_MINI_OWNERSHIP: loan {loan} already active"));
                }
                match kind {
                    AccessKind::Shared if mutable => {
                        return Err(format!("E_MINI_OWNERSHIP: shared borrow conflicts with mutable loan of owner {owner}"));
                    }
                    AccessKind::Mutable if mutable || shared != 0 => {
                        return Err(format!("E_MINI_OWNERSHIP: mutable borrow requires exclusive access to owner {owner}"));
                    }
                    _ => {}
                }
                loans[slot_index] = Some(Loan { owner, kind });
            }
            Operation::ReadThrough { owner, loan } => {
                if owner_state(owners, owner)? != OwnerState::Available {
                    return Err(format!("E_MINI_OWNERSHIP: borrowed read after owner {owner} became unavailable"));
                }
                let active = loans.get(loan).copied().flatten()
                    .ok_or_else(|| format!("E_MINI_OWNERSHIP: loan {loan} is not active"))?;
                if active.owner != owner {
                    return Err("E_MINI_OWNERSHIP: loan used with wrong owner".into());
                }
            }
            Operation::WriteThrough { owner, loan } => {
                if owner_state(owners, owner)? != OwnerState::Available {
                    return Err(format!("E_MINI_OWNERSHIP: borrowed write after owner {owner} became unavailable"));
                }
                let active = loans.get(loan).copied().flatten()
                    .ok_or_else(|| format!("E_MINI_OWNERSHIP: loan {loan} is not active"))?;
                if active.owner != owner || active.kind != AccessKind::Mutable {
                    return Err("E_MINI_OWNERSHIP: write requires matching mutable loan".into());
                }
            }
            Operation::EndBorrow { loan } => {
                let slot = loans.get_mut(loan)
                    .ok_or("E_MINI_OWNERSHIP: loan budget exceeded")?;
                if slot.take().is_none() {
                    return Err(format!("E_MINI_OWNERSHIP: loan {loan} is not active"));
                }
            }
            Operation::Drop { owner } => {
                if owner_state(owners, owner)? != OwnerState::Available {
                    return Err(format!("E_MINI_OWNERSHIP: owner {owner} dropped after move/drop"));
                }
                let (shared, mutable) = active_loans(loans, owner);
                if shared != 0 || mutable {
                    return Err(format!("E_MINI_OWNERSHIP: cannot drop borrowed owner {owner}"));
                }
                owners[owner] = Some(OwnerState::Dropped);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permits_shared_reads_and_ends_loan_before_write() {
        let events = [
            Operation::Create { owner: 0 },
            Operation::Borrow { owner: 0, loan: 0, kind: AccessKind::Shared },
            Operation::Borrow { owner: 0, loan: 1, kind: AccessKind::Shared },
            Operation::ReadThrough { owner: 0, loan: 0 },
            Operation::ReadThrough { owner: 0, loan: 1 },
            Operation::EndBorrow { loan: 0 },
            Operation::EndBorrow { loan: 1 },
            Operation::Write { owner: 0 },
            Operation::Drop { owner: 0 },
        ];
        assert_eq!(verify(&events).unwrap().max_active_loans, 2);
    }

    #[test]
    fn permits_one_mutable_loan_and_mutation_through_it() {
        let events = [
            Operation::Create { owner: 0 },
            Operation::Borrow { owner: 0, loan: 7, kind: AccessKind::Mutable },
            Operation::WriteThrough { owner: 0, loan: 7 },
            Operation::EndBorrow { loan: 7 },
            Operation::Drop { owner: 0 },
        ];
        assert_eq!(verify(&events).unwrap().operations_checked, 5);
    }

    #[test]
    fn rejects_use_after_move_and_double_move() {
        let moved = [
            Operation::Create { owner: 0 },
            Operation::Move { from: 0, to: 1 },
            Operation::Read { owner: 0 },
        ];
        assert!(verify(&moved).unwrap_err().contains("read after move"));
        let twice = [
            Operation::Create { owner: 0 },
            Operation::Move { from: 0, to: 1 },
            Operation::Move { from: 0, to: 2 },
        ];
        assert!(verify(&twice).unwrap_err().contains("move from unavailable"));
    }

    #[test]
    fn rejects_mutable_alias_and_read_write_conflicts() {
        let two_mut = [
            Operation::Create { owner: 0 },
            Operation::Borrow { owner: 0, loan: 0, kind: AccessKind::Mutable },
            Operation::Borrow { owner: 0, loan: 1, kind: AccessKind::Mutable },
        ];
        assert!(verify(&two_mut).unwrap_err().contains("mutable borrow requires exclusive"));
        let shared_mut = [
            Operation::Create { owner: 0 },
            Operation::Borrow { owner: 0, loan: 0, kind: AccessKind::Shared },
            Operation::Borrow { owner: 0, loan: 1, kind: AccessKind::Mutable },
        ];
        assert!(verify(&shared_mut).unwrap_err().contains("mutable borrow requires exclusive"));
        let direct_write = [
            Operation::Create { owner: 0 },
            Operation::Borrow { owner: 0, loan: 0, kind: AccessKind::Shared },
            Operation::Write { owner: 0 },
        ];
        assert!(verify(&direct_write).unwrap_err().contains("direct write conflicts"));
    }

    #[test]
    fn rejects_use_after_drop_and_write_through_shared_loan() {
        let after_drop = [Operation::Create { owner: 0 }, Operation::Drop { owner: 0 }, Operation::Read { owner: 0 }];
        assert!(verify(&after_drop).unwrap_err().contains("read after move/drop"));
        let shared_write = [Operation::Create { owner: 0 }, Operation::Borrow { owner: 0, loan: 0, kind: AccessKind::Shared }, Operation::WriteThrough { owner: 0, loan: 0 }];
        assert!(verify(&shared_write).unwrap_err().contains("write requires matching mutable"));
    }

    #[test]
    fn rejects_duplicate_loan_ids_and_ending_unknown_loans() {
        let duplicate = [Operation::Create { owner: 0 }, Operation::Borrow { owner: 0, loan: 0, kind: AccessKind::Shared }, Operation::Borrow { owner: 0, loan: 0, kind: AccessKind::Shared }];
        assert!(verify(&duplicate).unwrap_err().contains("already active"));
        assert!(verify(&[Operation::EndBorrow { loan: 0 }]).unwrap_err().contains("not active"));
    }

    #[test]
    fn rejects_move_and_drop_while_borrowed_and_invalid_loan_use() {
        let move_while_borrowed = [
            Operation::Create { owner: 0 },
            Operation::Borrow { owner: 0, loan: 0, kind: AccessKind::Shared },
            Operation::Move { from: 0, to: 1 },
        ];
        assert!(verify(&move_while_borrowed).unwrap_err().contains("cannot move"));
        let drop_while_borrowed = [
            Operation::Create { owner: 0 },
            Operation::Borrow { owner: 0, loan: 0, kind: AccessKind::Shared },
            Operation::Drop { owner: 0 },
        ];
        assert!(verify(&drop_while_borrowed).unwrap_err().contains("cannot drop"));
        let wrong_owner = [
            Operation::Create { owner: 0 },
            Operation::Create { owner: 1 },
            Operation::Borrow { owner: 0, loan: 0, kind: AccessKind::Shared },
            Operation::ReadThrough { owner: 1, loan: 0 },
        ];
        assert!(verify(&wrong_owner).unwrap_err().contains("wrong owner"));
    }
}

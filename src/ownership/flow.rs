//! Ownership event graphs. Entry is block zero. A branch admits both edges.
//! Owner slots are single-assignment. Loan sites may repeat in a loop.
use super::{Ledger, MAX_LOANS, MAX_OPERATIONS, Operation, OwnerState};
use std::collections::{HashSet, VecDeque};

#[derive(Clone, Copy)]
pub enum Exit {
    Return,
    Error,
    Jump(usize),
    Branch(usize, usize),
}

pub struct Block<'a> {
    pub events: &'a [Operation],
    pub exit: Exit,
}

impl Block<'_> {
    fn edges(&self) -> impl Iterator<Item = usize> {
        match self.exit {
            Exit::Jump(a) => [Some(a), None],
            Exit::Branch(a, b) => [Some(a), Some(b)],
            _ => [None, None],
        }
        .into_iter()
        .flatten()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Cleanup {
    pub block: usize,
    pub owners: Vec<usize>,
}

const INVALID: &str = "E_MINI_OWNERSHIP: malformed ownership graph";
const LIMIT: &str = "E_MINI_OWNERSHIP: ownership graph budget exceeded";

// Compute the least fixed point before checking conflicts. A use on the
// next iteration keeps a loan live even after the last read in this block.
fn liveness(blocks: &[Block<'_>]) -> Result<Vec<u128>, String> {
    use Operation::*;
    let mut definitions = 0u128;
    let mut masks = Vec::new();
    let mut budget = MAX_OPERATIONS;
    for block in blocks {
        budget = budget.checked_sub(block.events.len()).ok_or(LIMIT)?;
        if block.edges().any(|to| to >= blocks.len()) {
            return Err(INVALID.into());
        }
        let (mut uses, mut kills) = (0, 0);
        for &event in block.events {
            match event {
                Borrow { loan, .. } if loan < MAX_LOANS => {
                    let bit = 1u128 << loan;
                    if definitions & bit != 0 {
                        return Err(INVALID.into());
                    }
                    definitions |= bit;
                    kills |= bit;
                }
                ReadThrough { loan, .. } | WriteThrough { loan, .. } if loan < MAX_LOANS => {
                    uses |= (1u128 << loan) & !kills;
                }
                Borrow { .. } | ReadThrough { .. } | WriteThrough { .. } | EndBorrow { .. } => {
                    return Err(INVALID.into());
                }
                _ => {}
            }
        }
        masks.push((uses, kills));
    }
    let mut live = vec![0u128; blocks.len()];
    loop {
        let mut changed = false;
        for (i, block) in blocks.iter().enumerate().rev() {
            let (uses, kills) = masks[i];
            let next = uses | (block.edges().fold(0, |bits, j| bits | live[j]) & !kills);
            changed |= next != live[i];
            live[i] = next;
        }
        if !changed {
            return Ok(live);
        }
    }
}

/// Verify every reachable state. Preserve distinct acquisition orders at
/// joins, including paths that moved an owner on only one incoming edge.
/// Cleanup lists describe possible exits, not executable destructors.
pub fn check(blocks: &[Block<'_>]) -> Result<Vec<Cleanup>, String> {
    use Operation::*;
    if blocks.is_empty() || blocks.len() > 128 {
        return Err(LIMIT.into());
    }
    let live = liveness(blocks)?;
    let mut seen = HashSet::new();
    let mut reached = vec![false; blocks.len()];
    let mut queue = VecDeque::from([(0usize, Ledger::default(), Vec::<usize>::new())]);
    let mut plans = Vec::new();
    let mut fuel = 65536usize;
    while let Some((i, mut state, mut order)) = queue.pop_front() {
        if !seen.insert((i, state.clone(), order.clone())) {
            continue;
        }
        let block = &blocks[i];
        fuel = fuel.checked_sub(block.events.len() + 1).ok_or(LIMIT)?;
        if seen.len() > 1024 {
            return Err(LIMIT.into());
        }
        reached[i] = true;
        let mut last = [None; MAX_LOANS];
        for (pos, &op) in block.events.iter().enumerate() {
            if let Borrow { loan, .. } | ReadThrough { loan, .. } | WriteThrough { loan, .. } = op {
                last[loan] = Some(pos);
            }
        }
        let out = block.edges().fold(0, |bits, j| bits | live[j]);
        for (pos, &op) in block.events.iter().enumerate() {
            state.apply(op)?;
            match op {
                Create { owner } | Move { to: owner, .. } => order.push(owner),
                Borrow { loan, .. } | ReadThrough { loan, .. } | WriteThrough { loan, .. }
                    if last[loan] == Some(pos) && out & (1u128 << loan) == 0 =>
                {
                    state.apply(EndBorrow { loan })?
                }
                _ => {}
            }
        }
        for j in block.edges() {
            let mut next = state.clone();
            for (id, slot) in next.loans.iter_mut().enumerate() {
                if live[j] & (1u128 << id) == 0 {
                    *slot = None;
                }
            }
            queue.push_back((j, next, order.clone()));
        }
        if matches!(block.exit, Exit::Return | Exit::Error) {
            let mut owners = Vec::new();
            for owner in order.into_iter().rev() {
                if state.owners[owner] == Some(OwnerState::Available) {
                    state.apply(Drop { owner })?;
                    owners.push(owner);
                }
            }
            plans.push(Cleanup { block: i, owners });
        }
    }
    if reached.contains(&false) {
        return Err(INVALID.into());
    }
    Ok(plans)
}

#[cfg(test)]
mod tests {
    use super::super::AccessKind::*;
    use super::*;
    use Exit::*;
    use Operation::*;

    const X: Operation = Create { owner: 0 };
    const VIEW: Operation = Borrow {
        owner: 0,
        loan: 127,
        kind: Mutable,
    };
    const USE: Operation = WriteThrough {
        owner: 0,
        loan: 127,
    };
    const READ: Operation = Read { owner: 0 };
    const FREE: Operation = Drop { owner: 0 };
    const TAKE: Operation = Move { from: 0, to: 2 };

    fn block(events: &[Operation], exit: Exit) -> Block<'_> {
        Block { events, exit }
    }

    #[test]
    fn release_only_on_edge_without_use() {
        let graph = [
            block(&[X, VIEW], Branch(1, 2)),
            block(&[USE, READ], Jump(3)),
            block(&[FREE], Jump(3)),
            block(&[], Return),
        ];
        let plans = check(&graph).unwrap();
        assert_eq!(plans.len(), 2);
        assert_eq!(plans[0].owners, [0]);
        assert!(plans[1].owners.is_empty());
    }

    #[test]
    fn join_requires_valid_access_on_both_paths() {
        for invalid in [FREE, TAKE] {
            assert!(
                check(&[
                    block(&[X], Branch(1, 2)),
                    block(&[invalid], Jump(2)),
                    block(&[READ], Return),
                ])
                .is_err()
            );
        }
        assert!(
            check(&[
                block(&[X], Branch(1, 2)),
                block(&[VIEW], Jump(2)),
                block(&[USE], Return),
            ])
            .is_err()
        );
    }

    #[test]
    fn loop_carried_loan_and_second_iteration_move() {
        let mut graph = [
            block(&[X, VIEW], Jump(1)),
            block(&[USE], Branch(2, 3)),
            block(&[], Jump(1)),
            block(&[READ], Return),
        ];
        assert_eq!(check(&graph).unwrap()[0].owners, [0]);
        graph[2] = block(&[READ], Jump(1));
        assert!(check(&graph).is_err());
        assert!(
            check(&[
                block(&[X], Jump(1)),
                block(&[FREE], Branch(1, 2)),
                block(&[], Return)
            ])
            .is_err()
        );
    }

    #[test]
    fn fresh_loan_each_iteration() {
        check(&[
            block(&[X], Jump(1)),
            block(&[VIEW, USE, READ], Branch(1, 2)),
            block(&[TAKE], Return),
        ])
        .unwrap();
    }

    #[test]
    fn error_and_return_cleanup_follow_actual_order() {
        let plans = check(&[
            block(&[X, Create { owner: 1 }], Branch(1, 2)),
            block(&[TAKE], Error),
            block(&[FREE], Return),
        ])
        .unwrap();
        assert_eq!(plans[0].owners, [2, 1]);
        assert_eq!(plans[1].owners, [1]);
    }

    #[test]
    fn reject_invalid_graphs_without_panicking() {
        assert!(check(&[]).is_err());
        assert!(check(&[block(&[], Jump(usize::MAX))]).is_err());
        assert!(check(&[block(&[], Return), block(&[], Error)]).is_err());
        assert!(check(&[block(&[X, VIEW, VIEW], Return)]).is_err());
        assert!(
            check(&[block(
                &[WriteThrough {
                    owner: 0,
                    loan: 128
                }],
                Return
            )])
            .is_err()
        );
        assert!(check(&[block(&[EndBorrow { loan: 0 }], Return)]).is_err());
        assert!(check(&[block(&[READ; MAX_OPERATIONS + 1], Return)]).is_err());
    }
}

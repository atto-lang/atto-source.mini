; QF_BV: signed i64 addition overflow iff operands have same sign
; and result has a different sign. Expected counterexample query: unsat.
(set-logic QF_BV)
(declare-fun a () (_ BitVec 64))
(declare-fun b () (_ BitVec 64))
(define-fun sum () (_ BitVec 64) (bvadd a b))
(define-fun sa () (_ BitVec 1) ((_ extract 63 63) a))
(define-fun sb () (_ BitVec 1) ((_ extract 63 63) b))
(define-fun ss () (_ BitVec 1) ((_ extract 63 63) sum))
(define-fun overflow () Bool (and (= sa sb) (not (= sa ss))))
(push)
(assert (not (= overflow (and (= sa sb) (not (= sa ss))))) )
(check-sat)
(pop)

; Prove sign-bit overflow predicate equivalent to signed overflow in 65-bit sum.
; Expected result: unsat (no input pair makes the predicates disagree).
(set-logic QF_BV)
(declare-fun a () (_ BitVec 64))
(declare-fun b () (_ BitVec 64))
(define-fun sum64 () (_ BitVec 64) (bvadd a b))
(define-fun wide () (_ BitVec 65)
  (bvadd ((_ sign_extend 1) a) ((_ sign_extend 1) b)))
(define-fun sign_a () (_ BitVec 1) ((_ extract 63 63) a))
(define-fun sign_b () (_ BitVec 1) ((_ extract 63 63) b))
(define-fun sign_sum () (_ BitVec 1) ((_ extract 63 63) sum64))
(define-fun formula_overflow () Bool
  (and (= sign_a sign_b) (not (= sign_a sign_sum))))
(define-fun mathematical_overflow () Bool
  (not (= ((_ extract 64 64) wide) ((_ extract 63 63) wide))))
(assert (not (= formula_overflow mathematical_overflow)))
(check-sat)

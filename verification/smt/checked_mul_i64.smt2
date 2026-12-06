; Signed i64 multiplication overflow equivalence query.
; Mathematical signed product is computed at 128 bits. It fits i64 exactly
; iff the upper 64 bits are the sign extension of the low 64-bit result.
; Expected result: UNSAT (no counterexample to the equivalence).
(set-logic QF_BV)
(declare-fun a () (_ BitVec 64))
(declare-fun b () (_ BitVec 64))
(define-fun wide () (_ BitVec 128)
  (bvmul ((_ sign_extend 64) a) ((_ sign_extend 64) b)))
(define-fun low () (_ BitVec 64) ((_ extract 63 0) wide))
(define-fun high () (_ BitVec 64) ((_ extract 127 64) wide))
(define-fun expected_high () (_ BitVec 64)
  (ite (= ((_ extract 63 63) low) #b1)
       #xffffffffffffffff
       #x0000000000000000))
(assert (not (= high expected_high)))
(check-sat)

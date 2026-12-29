; Signed i64 multiplication overflow equivalence query.
; Mathematical signed product is computed at 128 bits. It fits i64 exactly
; iff the upper 64 bits are the sign extension of the low 64-bit result.
; Expected result: UNSAT (no counterexample to the equivalence).
(set-logic QF_BV)
; Every signed i64 product fits in signed i128. Prove the narrowing
; criterion for every i128 value, including products, without bit-blasting
; a multiplier. This does not verify machine instruction selection.
(declare-const wide (_ BitVec 128))
(define-fun low () (_ BitVec 64) ((_ extract 63 0) wide))
(define-fun high () (_ BitVec 64) ((_ extract 127 64) wide))
(define-fun expected_high () (_ BitVec 64)
  (ite (= ((_ extract 63 63) low) #b1)
       #xffffffffffffffff
       #x0000000000000000))
(define-fun fits_by_sign_extension () Bool (= high expected_high))
(define-fun fits_by_range () Bool
  (and (bvsle #xffffffffffffffff8000000000000000 wide)
       (bvsle wide #x00000000000000007fffffffffffffff)))
(assert (xor fits_by_sign_extension fits_by_range))
(check-sat)

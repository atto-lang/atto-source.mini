; Search for any disagreement between the RV64 lowering predicates and
; signed representability. The 65-bit operations below cannot overflow.
(set-logic QF_BV)
(declare-const a (_ BitVec 64))
(declare-const b (_ BitVec 64))
(define-fun aw () (_ BitVec 65) ((_ sign_extend 1) a))
(define-fun bw () (_ BitVec 65) ((_ sign_extend 1) b))
(define-fun over ((v (_ BitVec 65))) Bool
  (not (= v ((_ sign_extend 1) ((_ extract 63 0) v)))))
(define-fun negative ((v (_ BitVec 64))) Bool (bvslt v (_ bv0 64)))
(define-fun sum () (_ BitVec 64) (bvadd a b))
(define-fun diff () (_ BitVec 64) (bvsub a b))
(define-fun add_flag () Bool
  (negative (bvand (bvxor a sum) (bvxor b sum))))
(define-fun sub_flag () Bool
  (negative (bvand (bvxor a diff) (bvxor a b))))
(define-fun neg_flag () Bool (= a #x8000000000000000))

; Any signed i64 product fits in 128 bits. Treat its halves as arbitrary
; to cover every product without assuming properties of the multiplier.
(declare-const high (_ BitVec 64))
(declare-const low (_ BitVec 64))
(define-fun mul_flag () Bool (not (= high (bvashr low (_ bv63 64)))))
(define-fun mul_over () Bool
  (not (= (concat high low) ((_ sign_extend 64) low))))
(assert (or (xor add_flag (over (bvadd aw bw)))
            (xor sub_flag (over (bvsub aw bw)))
            (xor neg_flag (over (bvneg aw)))
            (xor mul_flag mul_over)))
(check-sat)

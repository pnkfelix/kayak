;; => (18446744073709551600 0 1152921504606846975 -1152921504606846977 1329227995784915872903807060280344576 -340282366920938463463374607431768211456 1152921504606846976 3 18446744073709551600 6148914691236517200 0 0 1152921504606846976 -295147905179352825856 -2304 5 230584300921369395200 1 1 0 1 1 1)
;; Integers past a fixnum (C572), bignums as Fixpt's: sums, differences and
;; products past one and back; `max` and `min` of them; division of them,
;; and of the least fixnum by -1; literals past a fixnum and past an
;; `i64`; `int->i64`'s low 64 bits; a loop making many, collected (kc-steps'
;; heap of a few words); comparisons of them, `int?`, and `int->string`.
(define big int (* 1152921504606846975 16))
(define past int 1152921504606846976)
(define huge int -340282366920938463463374607431768211456)
(define least int -1152921504606846976)
(define count-up (subr (maxeff (read @globals) spin) (int int) int)
  (lambda (n acc) (if (= n 0) acc (count-up (- n 1) (+ acc past)))))
(define bit (subr pure (bool) int) (lambda (b) (if b 1 0)))
(list big (- big big) (+ past -1) (- (- 0 past) 1) (* past past) huge
      (max past 3) (min past 3) (max huge big)
      (quotient big 3) (remainder big 7) (modulo (- 0 big) 7) (quotient least -1)
      (quotient huge past) (remainder huge (+ past 3))
      (i64->int (int->i64 (+ 18446744073709551616 5))) (count-up 200 0)
      (bit (< past big)) (bit (= past 1152921504606846976)) (bit (> huge big)) (bit (<= big big)) (bit (int? past))
      (bit (string=? (int->string huge) "-340282366920938463463374607431768211456")))

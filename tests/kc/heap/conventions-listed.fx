;; => (10 2 10)
;; The conventions as lists of strings (`native-convention`,
;; `native-conventions`), made again and again, kept through collections:
;; a declaration's strings and pairs, some 14 KB, were made in one room
;; past `LARGE_BYTES`, a large object of its own, which the collector took
;; for one object, the strings and pairs in it none (C819: under the
;; stress mode, verified, "a field's word … points into the allocation
;; …, at no object"). Each string now its own room. Ten clauses each;
;; two supported, on kc as on Fixpt (its own two).
(define-type strs (listof string acyclic))
(define* again (subr (maxeff (read @globals) spin) (int) int)
  (lambda (n)
    (if (= n 0)
        0
        (begin (the strs (native-convention))
               (the (listof strs acyclic) (native-conventions))
               (again (- n 1))))))
(define one strs (the strs (native-convention)))
(define all (listof strs acyclic) (the (listof strs acyclic) (native-conventions)))
(again 100)
(list (list-length one) (list-length all) (list-length (car all)))

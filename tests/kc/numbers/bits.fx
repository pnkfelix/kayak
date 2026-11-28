;; => (8 -2 -6 -1 0 -18446744073709551616 0 36893488147419103233 1180591620717411303424 -3 -1 -2 0 -18446744073709551616 4 -1 0)
;; An `int`'s bits (C573), two's complement of any size, as FX-26's (SRFI
;; 151's names): `bitwise-and`, `-ior`, `-xor` of fixnums and of bignums,
;; `bitwise-not`, and `arithmetic-shift` left by a positive count, right
;; (the floor) by a negative one, a count past an `i64` right leaving the
;; sign alone.
(define two64 int 18446744073709551616)
(list (bitwise-and 12 10) (bitwise-ior -12 10) (bitwise-xor -1 5) (bitwise-not 0)
      (bitwise-and -36893488147419103232 36893488147419103231) (bitwise-not (- two64 1))
      (bitwise-and two64 1) (bitwise-ior 36893488147419103232 1)
      (arithmetic-shift 1 70) (arithmetic-shift -5 -1) (arithmetic-shift -1180591620717411303424 -70)
      (arithmetic-shift -1180591620717411303425 -70) (arithmetic-shift 7 -3)
      (arithmetic-shift -9223372036854775808 1)
      (arithmetic-shift (* two64 4) -64) (arithmetic-shift -5 -100000000000000000000) (arithmetic-shift 5 -100000000000000000000))

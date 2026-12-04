; Multi-byte integers in bytes (Fixpt's f16bc984, kayak's request; C674),
; of a whole bytevector, as Fixpt's run/byte-ints.fx but for its views,
; which kayak has not carried yet: 16, 32 and 64 bits, signed and not,
; little- and big-endian, at any offset; the endianness quoted (Fixpt's
; compiler's `%fx26-bytevector-int-ref-at` and `-set-at!`) and a
; variable's (the primitive by name); a u64 past a fixnum each way.
(define big-end symbol 'big)
(define* go (subr (maxeff (read (globals big-end)) (alloc @b) (read @b) (write @b)) () (listof int acyclic))
  (lambda ()
    (let ((bv (the (bytevectorof @b) (make-bytevector 32 (int->u8 255)))))
      (begin
        (bytevector-s32-set! bv 4 -2 'little)
        (bytevector-u16-set! bv 0 4660 big-end)
        (bytevector-u64-set! bv 16 18446744073709551615 'big)
        (bytevector-s64-set! bv 24 (- (- 0 9223372036854775807) 1) 'little)
        (list (bytevector-u16-ref bv 1 'little) (bytevector-s16-ref bv 0 big-end)
              (bytevector-u32-ref bv 3 'big) (bytevector-s32-ref bv 4 'little)
              (bytevector-s64-ref bv 1 'little) (bytevector-u64-ref bv 0 'big)
              (bytevector-u64-ref bv 16 'little) (bytevector-s64-ref bv 16 big-end)
              (bytevector-s64-ref bv 24 'little) (bytevector-u64-ref bv 24 'little))))))
(go)

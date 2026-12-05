;;; Bytes views on tier 1 (C703, Fixpt's `heap/views.rs`): a whole
;;; bytevector, frozen, and slices of it, a slice of a slice one of the
;;; owner's; their lengths, bytes, multi-byte reads at a slice's offset
;;; (little and big, signed and not), equality, copies, and UTF-8 of a
;;; slice.
(define bv (letfreeze r (the (bytevectorof r) (utf8->bytes (string->utf8 "\x1;\x2;\x3;\x4;\x5;\x6;\x7;\x8;\xff;\xfe;hey")))))
(define a (bytes-slice bv 1 13))
(define b (bytes-slice a 2 10))
(define main (subr (read (globals a b bv)) () string)
  (lambda ()
    (string-append
      (int->string (+ 0 (bytes-length a))) " "
      (int->string (+ 0 (bytes-length b))) " "
      (int->string (u8->int (bytes-u8-ref b 0))) " "
      (int->string (bytes-u32-ref b 0 'little)) " "
      (int->string (bytes-u32-ref b 0 'big)) " "
      (int->string (bytes-s16-ref b 5 'little)) " "
      (int->string (bytes-s64-ref a 1 'little)) " "
      (int->string (bytes-u64-ref a 1 'big)) " "
      (if (bytes=? (bytes-slice a 2 4) (bytes-slice bv 3 5)) "same" "apart") " "
      (if (bytes=? b a) "same" "apart") " "
      (int->string (+ 0 (bytevector-length (bytes->bytevector b)))) " "
      (tagcase (bytes->utf8 (bytes-slice bv 10 13))
        (text t (utf8->string t))
        (bad k "bad")))))
(main)

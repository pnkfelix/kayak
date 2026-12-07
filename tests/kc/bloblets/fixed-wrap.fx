;; => (-128 255 0 1 2147483647 -2 1 4294967295)
;; Fixed-width integers wrap (C747, Fixpt's `fixed_op`): `int->T` of any
;; integer, arithmetic, shifts by the width's count.
(list (i8->int (int->i8 128)) (u8->int (int->u8 -1)) (u8->int (u8+ (int->u8 255) (int->u8 1)))
      (if (i32< (int->i32 -1) (int->i32 0)) 1 0) (i32->int (i32- (int->i32 -2147483648) (int->i32 1)))
      (i32->int (i32-shl (int->i32 -1) 33)) (u32->int (u32-shr (int->u32 2) 1))
      (u32->int (u32-not (int->u32 0))))

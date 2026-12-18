extern crate stack_dst;

type Value2w<T /*: ?Sized*/> = stack_dst::Value<T, ::stack_dst::buffers::Ptr2>;
type Value8w<T /*: ?Sized*/> = stack_dst::Value<T, ::stack_dst::buffers::Ptr8>;

#[test]
// A trivial check that ensures that methods are correctly called
fn trivial_type() {
    let val = Value2w::<dyn PartialEq<u32>>::new_stable(1234u32, |p| p).unwrap();
    assert!(*val == 1234);
    assert!(*val != 1233);
}

#[test]
// Create an instance with a Drop implementation, and ensure the drop handler fires when destructed
// This also ensures that lifetimes are correctly handled
fn ensure_drop() {
    use std::cell::Cell;
    #[derive(Debug)]
    struct Struct<'a>(&'a Cell<bool>);
    impl<'a> Drop for Struct<'a> {
        fn drop(&mut self) {
            self.0.set(true);
        }
    }

    let flag = Cell::new(false);
    let val = Value2w::<dyn std::fmt::Debug>::new_stable(Struct(&flag), |p| p).unwrap();
    assert!(flag.get() == false);
    drop(val);
    assert!(flag.get() == true);
}

#[test]
fn many_instances() {
    trait TestTrait {
        fn get_value(&self) -> u32;
    }

    #[inline(never)]
    fn instance_one() -> Value2w<dyn TestTrait> {
        #[derive(Debug)]
        struct OneStruct(u32);
        impl TestTrait for OneStruct {
            fn get_value(&self) -> u32 {
                self.0
            }
        }
        Value2w::new_stable(OneStruct(12345), |p| p as _).unwrap()
    }

    #[inline(never)]
    fn instance_two() -> Value2w<dyn TestTrait> {
        #[derive(Debug)]
        struct TwoStruct;
        impl TestTrait for TwoStruct {
            fn get_value(&self) -> u32 {
                54321
            }
        }
        Value2w::new_stable(TwoStruct, |p| p as _).unwrap()
    }

    let i1 = instance_one();
    let i2 = instance_two();
    assert_eq!(i1.get_value(), 12345);
    assert_eq!(i2.get_value(), 54321);
}

#[test]
fn closure() {
    let v1 = 1234u64;
    let c: Value8w<dyn Fn() -> String> = Value8w::new_stable(|| format!("{}", v1), |p| p as _)
        .map_err(|_| "Oops")
        .unwrap();
    assert_eq!(c(), "1234");
}

#[test]
fn oversize() {
    use std::any::Any;
    const MAX_SIZE_PTRS: usize = 7;
    assert!(Value8w::<dyn Any>::new_stable([0usize; MAX_SIZE_PTRS], |p| p).is_ok());
    assert!(Value8w::<dyn Any>::new_stable([0usize; MAX_SIZE_PTRS + 1], |p| p).is_err());
}

#[test]
fn option() {
    use std::any::Any;
    assert!(Some(Value8w::<dyn Any>::new_stable("foo", |p| p).unwrap()).is_some());
}

#[test]
#[should_panic]
fn stable_closure_different_pointer() {
    use std::fmt::Debug;
    static BIG_VALUE: [i32; 4] = [0, 0, 0, 0];
    // Type confusion via a different pointer
    let _ = Value8w::<dyn Debug>::new_stable(123, |_| &BIG_VALUE as &dyn Debug);
}
#[test]
#[should_panic]
fn stable_closure_subset() {
    use std::fmt::Debug;
    let _ = Value8w::<dyn Debug>::new_stable((1, 2), |v| &v.0 as &dyn Debug);
}

#[test]
fn replace_stable_drop_safety() {
    type C = ::std::sync::Arc<::std::sync::atomic::AtomicUsize>;
    struct Foo(bool, C);
    impl ::std::ops::Drop for Foo {
        fn drop(&mut self) {
            self.1.fetch_add(1, ::std::sync::atomic::Ordering::SeqCst);
            if self.0 {
                self.0 = false;
                panic!()
            }
        }
    }
    let v: C = Default::default();
    ::std::panic::catch_unwind(|| {
        let mut value = Value8w::<dyn std::any::Any>::new_stable(Foo(true,v.clone()), |p| p).ok().unwrap();
        value.replace_stable((), |p|p).ok().unwrap();
    }).err().unwrap();
    // Only two drops expected, as the panicking drop should not happen twice
    assert_eq!(v.load(std::sync::atomic::Ordering::Relaxed), 1, "Double-drop after panic-in-drop");
}

#[test]
fn replace_stable_double_stop() {
    struct Foo(::std::sync::Arc<::std::sync::atomic::AtomicUsize>);
    impl ::std::ops::Drop for Foo {
        fn drop(&mut self) {
            self.0.fetch_add(1, ::std::sync::atomic::Ordering::SeqCst);
        }
    }
    let count_1 = ::std::sync::Arc::new(::std::sync::atomic::AtomicUsize::new(0));
    let count_2 = ::std::sync::Arc::new(::std::sync::atomic::AtomicUsize::new(0));
    {
        let mut value = Value8w::<dyn std::any::Any>::new_stable(Foo(count_1.clone()), |p| p).ok().unwrap();
        value.replace_stable(Foo(count_2.clone()), |p|p).ok().unwrap();
    }
    // Only two drops expected, as the panicking drop should not happen twice
    assert_eq!(count_1.load(std::sync::atomic::Ordering::Relaxed), 1, "Wrong drop counts: 1");
    assert_eq!(count_2.load(std::sync::atomic::Ordering::Relaxed), 1, "Wrong drop counts: 2");
}

// Various checks that ensure that any way of creating a structure also checks the alignment
// - In the future, these would compile-error (using const-generics)
#[cfg(not(feature = "full_const_generics"))]
mod unaligned {
    use stack_dst::Value;
    use std::any::Any;

    type BufU8_16 = ::stack_dst::buffers::ArrayBuf<u8, ::stack_dst::buffers::n::U16>;

    #[test]
    #[should_panic]
    fn new_stable() {
        let _ = Value::<dyn Any, BufU8_16>::new_stable(1234u32, |v| v);
    }
    #[test]
    #[should_panic]
    fn in_buffer_stable() {
        let _ = Value::<dyn Any, _>::in_buffer_stable(
            [::std::mem::MaybeUninit::new(0u8); 16],
            1234u32,
            |v| v,
        );
    }
    #[test]
    #[should_panic]
    #[cfg(feature = "unsize")]
    fn new() {
        let _ = Value::<dyn Any, BufU8_16>::new(1234u32);
    }
    #[test]
    #[should_panic]
    #[cfg(feature = "unsize")]
    fn in_buffer() {
        let _ = Value::<dyn Any, _>::in_buffer([::std::mem::MaybeUninit::new(0u8); 16], 1234u32);
    }
    #[test]
    #[should_panic]
    #[cfg(all(feature = "unsize", feature = "alloc"))]
    fn new_or_boxed() {
        let _ = Value::<dyn Any, BufU8_16>::new_or_boxed(1234u32);
    }
    #[test]
    #[should_panic]
    fn empty_slice() {
        let _ = Value::<[u32], BufU8_16>::empty_slice();
    }
    #[test]
    #[should_panic]
    fn empty_slice_with_buffer() {
        let _ = Value::<[u32], _>::empty_slice_with_buffer([::std::mem::MaybeUninit::new(0u8); 16]);
    }
}

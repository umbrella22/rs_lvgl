use core::mem;
use core::ops::{Deref, DerefMut};
use core::pin::Pin;
use core::ptr::NonNull;

pub(crate) struct Box<T>(NonNull<T>);

impl<T> Box<T> {
    pub fn new(value: T) -> Self {
        let inner = Self::allocate();
        // SAFETY: `allocate` returns an aligned, exclusively owned block for `T`.
        unsafe { inner.as_ptr().write(value) };
        Self(inner)
    }

    // The block is uninitialized; the caller initializes it before use as `T`.
    fn allocate() -> NonNull<T> {
        assert!(
            crate::is_initialized(),
            "call rs_lvgl::init() before allocating"
        );
        let layout = core::alloc::Layout::new::<T>();
        NonNull::new(crate::allocator::allocate(layout).cast::<T>()).unwrap_or_else(|| {
            panic!(
                "Could not allocate {} bytes: {:?}",
                layout.size(),
                mem_info()
            )
        })
    }

    pub fn into_raw(self) -> *mut T {
        let b = mem::ManuallyDrop::new(self);
        b.0.as_ptr()
    }

    /// # Safety
    /// Take ownership of the live allocation returned by `Box::into_raw`
    /// exactly once. No alias may access the value through another owner.
    pub unsafe fn from_raw(ptr: *mut T) -> Self {
        assert!(ptr.is_aligned(), "Memory address not aligned!");
        Self(NonNull::new(ptr).expect("Pointer was null"))
    }
}

impl<T, const N: usize> Box<[mem::MaybeUninit<T>; N]> {
    /// Allocate an uninitialized array in LVGL memory without first building
    /// it on the caller's stack.
    pub fn pin_uninit() -> Pin<Self> {
        // SAFETY: an array of `MaybeUninit` has no initialization invariant, so
        // the fresh block is already a valid value. The pointer never moves.
        unsafe { Pin::new_unchecked(Self(Self::allocate())) }
    }
}

impl<T> Drop for Box<T> {
    fn drop(&mut self) {
        unsafe {
            // Drop the owned value before releasing its LVGL allocation.
            core::ptr::drop_in_place(self.0.as_ptr());
            crate::allocator::release(self.0.as_ptr().cast());
        }
    }
}

impl<T> DerefMut for Box<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.as_mut()
    }
}

impl<T> Deref for Box<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        unsafe { self.0.as_ref() }
    }
}

impl<T> AsMut<T> for Box<T> {
    fn as_mut(&mut self) -> &mut T {
        unsafe { self.0.as_mut() }
    }
}

impl<T: Clone> Clone for Box<T> {
    fn clone(&self) -> Self {
        unsafe { Self::new(self.0.as_ref().clone()) }
    }
}

fn mem_info() -> rs_lvgl_sys::lv_mem_monitor_t {
    let mut info = core::mem::MaybeUninit::<rs_lvgl_sys::lv_mem_monitor_t>::uninit();
    unsafe {
        rs_lvgl_sys::lv_mem_monitor(info.as_mut_ptr());
        info.assume_init()
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::mem::mem_info;
    use crate::*;
    use std::vec::Vec;

    #[test]
    fn dropping_box_runs_value_destructor() {
        use core::cell::Cell;
        struct Dropped<'a>(&'a Cell<usize>);
        impl Drop for Dropped<'_> {
            fn drop(&mut self) {
                self.0.set(self.0.get() + 1);
            }
        }
        tests::initialize_test(false);
        let drops = Cell::new(0);
        drop(Box::new(Dropped(&drops)));
        assert_eq!(drops.get(), 1);
    }

    #[test]
    fn place_value_in_lv_mem() {
        tests::initialize_test(false);

        let v = Box::new(5);
        drop(v);
        let v = Box::new(10);
        drop(v);
    }

    #[test]
    fn place_complex_value_in_lv_mem() {
        tests::initialize_test(false);

        #[repr(C)]
        #[derive(Debug)]
        struct Point {
            x: u64,
            y: i8,
            t: i32,
            disp: i32,
        }

        let initial_mem_info = mem_info();

        let mut keep = Vec::new();
        for i in 0..100 {
            let p = Point {
                x: i,
                y: 42,
                t: 0,
                disp: -100,
            };

            println!("{:?}", p);
            let mut b = Box::new(p);

            println!("memory address is {:p}", b.as_mut());

            let point = b.as_mut();
            if point.x != i {
                println!("{:?}", point);
            }
            assert_eq!(point.x, i);

            let info = mem_info();
            println!("mem info: {:?}", &info);
            keep.push(b);
        }
        drop(keep);

        let final_info = mem_info();
        println!("mem info: {:?}", &final_info);

        assert_eq!(initial_mem_info.free_size, final_info.free_size);
    }

    #[test]
    fn clone_object_in_lv_mem() {
        crate::tests::initialize_test(false);

        let v1 = Box::new(5);
        let v2 = v1.clone();

        assert_eq!(*v1, *v2);
        assert_ne!(v1.0, v2.0);
    }
}

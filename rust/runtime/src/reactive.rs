//! Owner-local scalar signals. Dependency lists come from the compiler; no
//! global collector, subscribers, per-read allocations or scheduled jobs.
use super::Result;
use core::cell::{Cell, RefCell};

pub struct Signal<T> {
    value: RefCell<T>,
    version: Cell<u64>,
    same: fn(&T, &T) -> bool,
}

impl<T: Clone> Signal<T> {
    pub fn new(value: T, same: fn(&T, &T) -> bool) -> Self {
        Self {
            value: RefCell::new(value),
            version: Cell::new(0),
            same,
        }
    }
    pub fn get(&self) -> T {
        self.value.borrow().clone()
    }
    pub fn set(&self, next: T) {
        let mut value = self.value.borrow_mut();
        if !(self.same)(&value, &next) {
            *value = next;
            self.version.set(self.version.get().wrapping_add(1));
        }
    }
    pub fn version(&self) -> u64 {
        self.version.get()
    }
}

// Object.is for numbers: +0 and -0 can produce different derived values.
pub fn same_number(a: &f64, b: &f64) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

/// A failed computation does not publish a snapshot. The closure captures
/// earlier bindings by reference; the AOT never creates a dependency cycle.
pub fn memo<T: Clone, const N: usize>(
    versions: impl Fn() -> [u64; N],
    compute: impl Fn() -> Result<T>,
) -> impl Fn() -> Result<T> {
    let cache = RefCell::new(None::<([u64; N], T)>);
    move || {
        let key = versions();
        if let Some((_, value)) = cache.borrow().as_ref().filter(|(old, _)| *old == key) {
            return Ok(value.clone());
        }
        let value = compute()?;
        cache.replace(Some((key, value.clone())));
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn memo_deduplicates_and_retries_errors() {
        let x = Signal::new(0., same_number);
        let count = Cell::new(0);
        let derived = memo(
            || [x.version()],
            || {
                count.set(count.get() + 1);
                if count.get() == 1 {
                    return Err("failed".into());
                }
                Ok(x.get().is_sign_negative())
            },
        );
        assert!(derived().is_err());
        assert!(!derived().unwrap());
        x.set(0.);
        assert!(!derived().unwrap());
        x.set(-0.);
        assert!(derived().unwrap());
        assert_eq!(count.get(), 3);
        x.set(f64::NAN);
        x.set(-f64::NAN);
        assert_eq!(x.version(), 2);
    }
}

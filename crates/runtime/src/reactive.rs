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
pub fn number_key(n: f64) -> u64 {
    if n.is_nan() {
        f64::NAN.to_bits()
    } else {
        n.to_bits()
    }
}

pub fn same_number(a: &f64, b: &f64) -> bool {
    number_key(*a) == number_key(*b)
}

/// One pure expression per graphics function binding. The key contains
/// every input by value, so alternating instances can only evict each other.
pub struct Last<T, const N: usize>(RefCell<Option<([u64; N], Option<T>)>>);

impl<T: Clone, const N: usize> Last<T, N> {
    pub fn empty() -> Self {
        Self(RefCell::new(None))
    }

    // A changing caption would allocate a second string on every miss.
    // Admit it only after seeing the same inputs twice in succession.
    pub fn read_repeated(&self, key: [u64; N], compute: impl FnOnce() -> Result<T>) -> Result<T> {
        if self.0.borrow().as_ref().is_some_and(|(old, _)| *old == key) {
            return self.read(key, compute);
        }
        let value = compute()?;
        self.0.replace(Some((key, None)));
        Ok(value)
    }

    pub fn read(&self, key: [u64; N], compute: impl FnOnce() -> Result<T>) -> Result<T> {
        if let Some((_, Some(value))) = self.0.borrow().as_ref().filter(|(old, _)| *old == key) {
            return Ok(value.clone());
        }
        let value = compute()?;
        self.0.replace(Some((key, Some(value.clone()))));
        Ok(value)
    }
}

/// A failed computation does not publish a snapshot. The closure captures
/// earlier bindings by reference; the AOT never creates a dependency cycle.
pub fn memo<T: Clone, const N: usize>(
    versions: impl Fn() -> [u64; N],
    compute: impl Fn() -> Result<T>,
) -> impl Fn() -> Result<T> {
    let cache = Last::empty();
    move || cache.read(versions(), &compute)
}

// An output revision is observable only by generated guards. Keep it out of
// ordinary memos and never clone a string just to inspect its revision.
struct Snapshot<T, const N: usize> {
    inputs: [u64; N],
    value: T,
    revision: u64,
}

pub struct Stable<T, const N: usize, V, F, S> {
    versions: V,
    compute: F,
    same: S,
    cache: RefCell<Option<Snapshot<T, N>>>,
}

pub fn stable<T, const N: usize, V, F, S>(versions: V, compute: F, same: S) -> Stable<T, N, V, F, S>
where
    V: Fn() -> [u64; N],
    F: Fn() -> Result<T>,
    S: Fn(&T, &T) -> bool,
{
    Stable {
        versions,
        compute,
        same,
        cache: RefCell::new(None),
    }
}

impl<T, const N: usize, V, F, S> Stable<T, N, V, F, S>
where
    V: Fn() -> [u64; N],
    F: Fn() -> Result<T>,
    S: Fn(&T, &T) -> bool,
{
    // Both entry points refresh. Returning the previous revision before
    // refreshing would let a guard skip the only read that could change it.
    fn read<R>(&self, select: impl FnOnce(&Snapshot<T, N>) -> R) -> Result<R> {
        let inputs = (self.versions)();
        if let Some(old) = self.cache.borrow().as_ref().filter(|s| s.inputs == inputs) {
            return Ok(select(old));
        }
        // No borrow or partial publication across a fallible computation.
        let value = (self.compute)()?;
        let mut slot = self.cache.borrow_mut();
        let revision = slot.as_ref().map_or(1, |old| {
            old.revision
                .wrapping_add(u64::from(!(self.same)(&old.value, &value)))
        });
        Ok(select(slot.insert(Snapshot {
            inputs,
            value,
            revision,
        })))
    }

    pub fn version(&self) -> Result<u64> {
        self.read(|s| s.revision)
    }

    pub fn get(&self) -> Result<T>
    where
        T: Clone,
    {
        self.read(|s| s.value.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changing_captions_only_store_the_key_until_repeated() {
        let cache = Last::empty();
        let calls = Cell::new(0);
        for n in [1, 2, 3, 3, 3, 3, 4] {
            let value = cache.read_repeated([n], || {
                calls.set(calls.get() + 1);
                Ok(n)
            });
            assert_eq!(value, Ok(n));
            if n != 3 {
                assert!(cache.0.borrow().as_ref().unwrap().1.is_none());
            }
        }
        assert_eq!(calls.get(), 5);
    }

    #[test]
    fn last_uses_every_input_and_retries_failures() {
        let cache = Last::empty();
        let read = |x, y, fail| {
            cache.read([number_key(x), y], || {
                if fail { Err("failed".into()) } else { Ok(y) }
            })
        };
        assert_eq!(read(0., 1, false), Ok(1));
        assert_eq!(read(0., 1, true), Ok(1));
        assert!(read(-0., 1, true).is_err());
        assert!(read(0., 2, true).is_err());
        assert_eq!(read(0., 2, false), Ok(2));
        assert_eq!(read(f64::NAN, 2, false), Ok(2));
        assert_eq!(read(-f64::NAN, 2, true), Ok(2));
    }

    #[test]
    fn output_revision_is_lazy_shared_and_retries_failed_refreshes() {
        let source = Signal::new(100, PartialEq::eq);
        let calls = Cell::new(0);
        let low = stable(
            || [source.version()],
            || {
                calls.set(calls.get() + 1);
                if source.get() < 30 && calls.get() == 3 {
                    return Err("retry".into());
                }
                Ok(source.get() < 30)
            },
            PartialEq::eq,
        );
        assert_eq!(calls.get(), 0);
        assert!(!low.get().unwrap());
        let first = low.version().unwrap();
        source.set(99);
        assert_eq!(low.version(), Ok(first));
        assert_eq!(low.version(), Ok(first));
        assert_eq!(calls.get(), 2);
        source.set(29);
        assert!(low.version().is_err());
        assert!(low.get().unwrap());
        assert_eq!(low.version(), Ok(first + 1));
        assert_eq!(calls.get(), 4);
    }

    #[test]
    fn stable_numbers_use_object_is_and_do_not_clone_on_version_reads() {
        let x = Signal::new(0, PartialEq::eq);
        let y = stable(
            || [x.version()],
            || Ok([0., -0., f64::NAN, -f64::NAN][x.get()]),
            same_number,
        );
        let initial = y.version().unwrap();
        x.set(1);
        assert_eq!(y.version(), Ok(initial + 1));
        assert!(y.get().unwrap().is_sign_negative());
        x.set(2);
        assert_eq!(y.version(), Ok(initial + 2));
        x.set(3);
        assert_eq!(y.version(), Ok(initial + 2));
        // A guard needs no Clone bound on the result.
        #[derive(PartialEq)]
        struct NotClone;
        assert!(
            stable(|| [], || Ok(NotClone), PartialEq::eq)
                .version()
                .is_ok()
        );
    }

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

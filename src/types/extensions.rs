use std::{
    any::{Any, TypeId},
    collections::HashMap,
    fmt,
    hash::{BuildHasherDefault, Hasher},
    sync::Arc,
};

// -------------------- Hasher --------------------

/// A hasher for [`TypeId`] values.
///
/// `TypeId` values are represented by `u64` hashes, so this hasher stores
/// the value directly instead of applying a general-purpose hash algorithm.
/// It is used internally by [`Extensions`] to optimize lookups by type.
///
/// This implementation is based on research from the
/// [`anymap`](https://github.com/chris-morgan/anymap) crate.
#[derive(Debug, Default)]
pub(crate) struct NoOpHasher(u64);

impl Hasher for NoOpHasher {
    fn write(&mut self, _bytes: &[u8]) {
        unimplemented!("This NoOpHasher can only handle u64s")
    }

    fn write_u64(&mut self, i: u64) {
        self.0 = i;
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

// -------------------- Extensions --------------------

/// A type map for storing request extensions.
///
/// Values are shared through `Arc`, allowing the extensions map to be cloned
/// without requiring the stored values themselves to implement `Clone`.
/// Each type can have at most one value in a map; inserting another value
/// of that concrete type replaces the previous entry.
#[derive(Clone, Default)]
pub struct Extensions {
    map: HashMap<TypeId, Arc<dyn Any + Send + Sync>, BuildHasherDefault<NoOpHasher>>,
}

impl Extensions {
    /// Creates an empty `Extensions`.
    #[inline]
    pub fn new() -> Extensions {
        Self::default()
    }

    /// Inserts a value into the extensions.
    ///
    /// If a value of the same type already exists, its entry is replaced
    /// and the previous value is returned as an `Arc`. Other clones of this
    /// extensions map may continue to hold the previous allocation.
    pub fn insert<T: Send + Sync + 'static>(&mut self, value: T) -> Option<Arc<T>> {
        self.map
            .insert(TypeId::of::<T>(), Arc::new(value))
            .and_then(|value| Arc::downcast::<T>(value).ok())
    }

    /// Checks whether a value of type `T` is stored in the extensions.
    pub fn contains<T: 'static>(&self) -> bool {
        self.map.contains_key(&TypeId::of::<T>())
    }

    /// Returns a shared reference to the value of type `T`, if present.
    pub fn get<T: 'static>(&self) -> Option<&T> {
        self.map
            .get(&TypeId::of::<T>())
            .and_then(|value| value.downcast_ref())
    }

    /// Returns a cloned `Arc` to the value of type `T`, if present.
    pub fn get_arc<T: Send + Sync + 'static>(&self) -> Option<Arc<T>> {
        self.map
            .get(&TypeId::of::<T>())
            .cloned()
            .and_then(|value| Arc::downcast::<T>(value).ok())
    }

    /// Returns a mutable reference to the value of type `T`, if present
    /// and uniquely owned.
    ///
    /// Returns `None` when the type is absent or the stored `Arc` is shared
    /// with another clone of the extensions map. Use [`get_or_insert`](Self::get_or_insert) or
    /// [`get_or_insert_with`](Self::get_or_insert_with) when copy-on-write mutation is required; those
    /// methods require `T: Clone`.
    pub fn get_mut<T: 'static>(&mut self) -> Option<&mut T> {
        self.map
            .get_mut(&TypeId::of::<T>())
            .and_then(Arc::get_mut)
            .and_then(|value| value.downcast_mut())
    }

    /// Returns a mutable reference to the value of type `T`, inserting
    /// `value` if no value of that type is already present.
    ///
    /// If the value is shared with another extensions map, it is cloned
    /// into a new allocation before returning a mutable reference. The
    /// supplied `value` is evaluated before the lookup, even when an entry
    /// already exists.
    pub fn get_or_insert<T: Send + Sync + Clone + 'static>(&mut self, value: T) -> &mut T {
        self.get_or_insert_with(|| value)
    }

    /// Returns a mutable reference to the value of type `T`, inserting
    /// a value computed by `default` if no value of that type is present.
    ///
    /// If the value is shared with another extensions map, it is cloned
    /// into a new allocation before returning a mutable reference. The
    /// closure is called only when no value of type `T` is present.
    pub fn get_or_insert_with<T, F>(&mut self, default: F) -> &mut T
    where
        T: Send + Sync + Clone + 'static,
        F: FnOnce() -> T,
    {
        let value = self
            .map
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Arc::new(default()));

        if Arc::get_mut(value).is_none() {
            let cloned = value
                .downcast_ref::<T>()
                .expect("Extensions map should contain a T value")
                .clone();

            *value = Arc::new(cloned);
        }

        Arc::get_mut(value)
            .and_then(|value| value.downcast_mut::<T>())
            .expect("Extensions map should contain a uniquely owned T value")
    }

    /// Removes this map's entry for `T` and returns the stored `Arc`, if present.
    ///
    /// Removing the entry does not invalidate values already obtained from
    /// this map or from its clones: those `Arc`s keep the allocation alive.
    /// Returns `None` only when this map has no entry of type `T`.
    pub fn remove<T: Send + Sync + 'static>(&mut self) -> Option<Arc<T>> {
        self.map
            .remove(&TypeId::of::<T>())
            .and_then(|value| Arc::downcast::<T>(value).ok())
    }

    /// Removes all values from the extensions.
    #[inline]
    pub fn clear(&mut self) {
        self.map.clear();
    }

    /// Moves all values from `other` into these extensions.
    ///
    /// If both maps contain a value of the same type, the value from
    /// `other` replaces the existing value.
    pub fn extend(&mut self, other: Extensions) {
        self.map.extend(other.map);
    }
}

impl fmt::Debug for Extensions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Extensions").finish()
    }
}

// -------------------- Tests --------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_remove() {
        let mut map = Extensions::new();

        map.insert::<i8>(123);
        assert!(map.get::<i8>().is_some());

        map.remove::<i8>();
        assert!(map.get::<i8>().is_none());
    }

    #[test]
    fn test_clear() {
        let mut map = Extensions::new();

        map.insert::<i8>(8);
        map.insert::<i16>(16);
        map.insert::<i32>(32);

        assert!(map.contains::<i8>());
        assert!(map.contains::<i16>());
        assert!(map.contains::<i32>());

        map.clear();

        assert!(!map.contains::<i8>());
        assert!(!map.contains::<i16>());
        assert!(!map.contains::<i32>());

        map.insert::<i8>(10);
        assert_eq!(*map.get::<i8>().unwrap(), 10);
    }

    #[test]
    fn test_integers() {
        static A: u32 = 8;

        let mut map = Extensions::new();

        map.insert::<i8>(8);
        map.insert::<i16>(16);
        map.insert::<i32>(32);
        map.insert::<i64>(64);
        map.insert::<i128>(128);
        map.insert::<u8>(8);
        map.insert::<u16>(16);
        map.insert::<u32>(32);
        map.insert::<u64>(64);
        map.insert::<u128>(128);
        map.insert::<&'static u32>(&A);
        assert!(map.get::<i8>().is_some());
        assert!(map.get::<i16>().is_some());
        assert!(map.get::<i32>().is_some());
        assert!(map.get::<i64>().is_some());
        assert!(map.get::<i128>().is_some());
        assert!(map.get::<u8>().is_some());
        assert!(map.get::<u16>().is_some());
        assert!(map.get::<u32>().is_some());
        assert!(map.get::<u64>().is_some());
        assert!(map.get::<u128>().is_some());
        assert!(map.get::<&'static u32>().is_some());
    }

    #[test]
    fn test_composition() {
        struct Magi<T>(pub T);

        struct Madoka {
            pub god: bool,
        }

        struct Homura {
            pub attempts: usize,
        }

        struct Mami {
            pub guns: usize,
        }

        let mut map = Extensions::new();

        map.insert(Magi(Madoka { god: false }));
        map.insert(Magi(Homura { attempts: 0 }));
        map.insert(Magi(Mami { guns: 999 }));

        assert!(!map.get::<Magi<Madoka>>().unwrap().0.god);
        assert_eq!(0, map.get::<Magi<Homura>>().unwrap().0.attempts);
        assert_eq!(999, map.get::<Magi<Mami>>().unwrap().0.guns);
    }

    #[test]
    fn test_extensions() {
        #[derive(Debug, PartialEq)]
        struct MyType(i32);

        let mut extensions = Extensions::new();

        extensions.insert(5i32);
        extensions.insert(MyType(10));

        assert_eq!(extensions.get(), Some(&5i32));
        assert_eq!(extensions.get_mut(), Some(&mut 5i32));

        assert_eq!(extensions.remove::<i32>(), Some(Arc::new(5i32)));
        assert!(extensions.get::<i32>().is_none());

        assert_eq!(extensions.get::<bool>(), None);
        assert_eq!(extensions.get(), Some(&MyType(10)));
    }

    #[test]
    fn test_extend() {
        #[derive(Debug, PartialEq)]
        struct MyType(i32);

        let mut extensions = Extensions::new();

        extensions.insert(5i32);
        extensions.insert(MyType(10));

        let mut other = Extensions::new();

        other.insert(15i32);
        other.insert(20u8);

        extensions.extend(other);

        assert_eq!(extensions.get(), Some(&15i32));
        assert_eq!(extensions.get_mut(), Some(&mut 15i32));

        assert_eq!(extensions.remove::<i32>(), Some(Arc::new(15i32)));
        assert!(extensions.get::<i32>().is_none());

        assert_eq!(extensions.get::<bool>(), None);
        assert_eq!(extensions.get(), Some(&MyType(10)));

        assert_eq!(extensions.get(), Some(&20u8));
        assert_eq!(extensions.get_mut(), Some(&mut 20u8));
    }

    #[test]
    fn test_get_or_insert() {
        // ----- Insert missing value
        let mut extensions = Extensions::new();
        *extensions.get_or_insert(1_u32) += 1;
        assert_eq!(extensions.get(), Some(&2_u32));

        // ----- Keep existing value
        let value = extensions.get_or_insert_with::<u32, _>(|| unreachable!());
        assert_eq!(*value, 2);
    }

    #[test]
    fn test_shared_values_are_copied_on_write() {
        // ----- Setup
        let mut original = Extensions::new();
        original.insert(1_u32);
        let mut clone = original.clone();

        // ----- Shared value
        assert!(clone.get_mut::<u32>().is_none());
        assert!(Arc::ptr_eq(
            &original.get_arc::<u32>().unwrap(),
            &clone.get_arc::<u32>().unwrap()
        ));

        // ----- Copied value
        *clone.get_or_insert(0_u32) = 2;
        assert_eq!(original.get(), Some(&1_u32));
        assert_eq!(clone.get(), Some(&2_u32));
    }

    #[test]
    fn test_debug_hides_values() {
        assert_eq!(format!("{:?}", Extensions::new()), "Extensions");
    }
}

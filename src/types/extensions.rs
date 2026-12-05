use std::{
    any::{Any, TypeId},
    collections::HashMap,
    fmt,
    hash::{BuildHasherDefault, Hasher},
};

/// A hasher for [`TypeId`] values.
///
/// `TypeId` values are represented by `u64` hashes, so this hasher stores
/// the value directly instead of applying a general-purpose hash algorithm.
/// It is used internally by [`Extensions`] to optimize lookups by type.
///
/// This implementation is based on research from the
/// [`anymap`](https://github.com/chris-morgan/anymap) crate.
#[derive(Debug, Default)]
struct NoOpHasher(u64);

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

/// A type map for storing request extensions.
///
/// Each value is stored under its [`TypeId`], so only one value of each
/// concrete type can be present at a time. Values must be `Send + Sync + 'static`.
///
/// Extensions are commonly used to attach request-specific data that can
/// later be retrieved by extractors or request handlers.
///
/// # Example
///
/// ```
/// use uniroute::Extensions;
///
/// let mut extensions = Extensions::new();
///
/// extensions.insert(42_u32);
/// extensions.insert(String::from("request metadata"));
///
/// assert_eq!(extensions.get::<u32>(), Some(&42));
/// assert_eq!(
///     extensions.get::<String>().map(String::as_str),
///     Some("request metadata")
/// );
/// ```
#[derive(Default)]
pub struct Extensions {
    // Use a no-op hasher with a standard HashMap for faster lookups on the small TypeId keys.
    map: HashMap<TypeId, Box<dyn Any + Send + Sync>, BuildHasherDefault<NoOpHasher>>,
}

impl Extensions {
    /// Creates an empty `Extensions`.
    #[inline]
    pub fn new() -> Extensions {
        Extensions {
            map: HashMap::default(),
        }
    }

    /// Inserts a value into the extensions.
    ///
    /// If a value of the same type is already stored, it is replaced and
    /// returned. Values of other types are left unchanged.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::Extensions;
    ///
    /// let mut extensions = Extensions::new();
    ///
    /// assert_eq!(extensions.insert(1_u32), None);
    /// assert_eq!(extensions.insert(2_u32), Some(1_u32));
    /// assert_eq!(extensions.get::<u32>(), Some(&2_u32));
    /// ```
    pub fn insert<T: Send + Sync + 'static>(&mut self, val: T) -> Option<T> {
        self.map
            .insert(TypeId::of::<T>(), Box::new(val))
            .and_then(downcast_owned)
    }

    /// Checks whether a value of type `T` is stored in the extensions.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::Extensions;
    ///
    /// let mut extensions = Extensions::new();
    ///
    /// assert!(!extensions.contains::<u32>());
    ///
    /// extensions.insert(1_u32);
    /// assert!(extensions.contains::<u32>());
    /// ```
    pub fn contains<T: Send + Sync + 'static>(&self) -> bool {
        self.map.contains_key(&TypeId::of::<T>())
    }

    /// Returns a shared reference to the value of type `T`, if present.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::Extensions;
    ///
    /// let mut extensions = Extensions::new();
    /// extensions.insert(1_u32);
    ///
    /// assert_eq!(extensions.get::<u32>(), Some(&1_u32));
    /// ```
    pub fn get<T: Send + Sync + 'static>(&self) -> Option<&T> {
        self.map
            .get(&TypeId::of::<T>())
            .and_then(|boxed| boxed.downcast_ref())
    }

    /// Returns a mutable reference to the value of type `T`, if present.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::Extensions;
    ///
    /// let mut extensions = Extensions::new();
    /// extensions.insert(1_u32);
    ///
    /// if let Some(value) = extensions.get_mut::<u32>() {
    ///     *value += 1;
    /// }
    ///
    /// assert_eq!(extensions.get::<u32>(), Some(&2_u32));
    /// ```
    pub fn get_mut<T: Send + Sync + 'static>(&mut self) -> Option<&mut T> {
        self.map
            .get_mut(&TypeId::of::<T>())
            .and_then(|boxed| boxed.downcast_mut())
    }

    /// Returns a mutable reference to the value of type `T`, inserting
    /// `value` if no value of that type is already present.
    ///
    /// If a value of type `T` already exists, the supplied value is discarded.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::Extensions;
    ///
    /// let mut extensions = Extensions::new();
    ///
    /// extensions.get_or_insert(Vec::<u32>::new()).push(1);
    /// extensions.get_or_insert(Vec::<u32>::new()).push(2);
    ///
    /// assert_eq!(extensions.get::<Vec<u32>>(), Some(&vec![1, 2]));
    /// ```
    pub fn get_or_insert<T: Send + Sync + 'static>(&mut self, value: T) -> &mut T {
        self.get_or_insert_with(|| value)
    }

    /// Returns a mutable reference to the value of type `T`, inserting a
    /// value computed by `default` if no value of that type is already present.
    ///
    /// The closure is only called when the extensions do not already contain
    /// a value of type `T`.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::Extensions;
    ///
    /// let mut extensions = Extensions::new();
    ///
    /// extensions.get_or_insert_with(Vec::<u32>::new).push(1);
    /// extensions.get_or_insert_with(Vec::<u32>::new).push(2);
    ///
    /// assert_eq!(extensions.get::<Vec<u32>>(), Some(&vec![1, 2]));
    /// ```
    pub fn get_or_insert_with<T: Send + Sync + 'static, F: FnOnce() -> T>(
        &mut self,
        default: F,
    ) -> &mut T {
        self.map
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(default()))
            .downcast_mut()
            .expect("Extensions map should now contain a T value")
    }

    /// Removes and returns the value of type `T`, if present.
    ///
    /// Values of other types are left unchanged.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::Extensions;
    ///
    /// let mut extensions = Extensions::new();
    /// extensions.insert(1_u32);
    ///
    /// assert_eq!(extensions.remove::<u32>(), Some(1_u32));
    /// assert!(!extensions.contains::<u32>());
    /// ```
    pub fn remove<T: Send + Sync + 'static>(&mut self) -> Option<T> {
        self.map.remove(&TypeId::of::<T>()).and_then(downcast_owned)
    }

    /// Removes all values from the extensions.
    ///
    /// # Example
    ///
    /// ```
    /// use uniroute::Extensions;
    ///
    /// let mut extensions = Extensions::new();
    /// extensions.insert(1_u32);
    ///
    /// extensions.clear();
    ///
    /// assert!(!extensions.contains::<u32>());
    /// ```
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

fn downcast_owned<T: Send + Sync + 'static>(boxed: Box<dyn Any + Send + Sync>) -> Option<T> {
    boxed.downcast().ok().map(|boxed| *boxed)
}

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

        assert_eq!(extensions.remove::<i32>(), Some(5i32));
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

        assert_eq!(extensions.remove::<i32>(), Some(15i32));
        assert!(extensions.get::<i32>().is_none());

        assert_eq!(extensions.get::<bool>(), None);
        assert_eq!(extensions.get(), Some(&MyType(10)));

        assert_eq!(extensions.get(), Some(&20u8));
        assert_eq!(extensions.get_mut(), Some(&mut 20u8));
    }
}

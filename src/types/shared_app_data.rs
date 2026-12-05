use std::{
    any::{Any, TypeId},
    collections::HashMap,
    hash::BuildHasherDefault,
    sync::Arc,
};

use crate::{Extensions, types::extensions::NoOpHasher};

/// A factory that populates application data for a worker.
///
/// The factory itself must be thread-safe because it is stored in the
/// shared router configuration. Its produced values do not need to be
/// thread-safe because the factory is invoked inside the worker.
pub type AppDataFactory = Arc<dyn Fn(&mut Extensions) + Send + Sync>;

#[derive(Default, Debug, Clone)]
pub(crate) struct SharedAppData {
    map: HashMap<TypeId, Arc<dyn Any + Send + Sync>, BuildHasherDefault<NoOpHasher>>,
}

impl SharedAppData {
    pub(crate) fn get<T: Send + Sync + 'static>(&self) -> Option<&T> {
        self.map
            .get(&TypeId::of::<T>())
            .and_then(|value| value.downcast_ref())
    }
    pub(crate) fn get_cloned<T: Send + Sync + 'static>(&self) -> Option<Arc<T>> {
        self.map
            .get(&TypeId::of::<T>())
            .cloned()
            .and_then(|value| Arc::downcast::<T>(value).ok())
    }
    pub(crate) fn insert_arc<T: Send + Sync + 'static>(&mut self, value: Arc<T>) {
        self.map.insert(TypeId::of::<T>(), value);
    }
}

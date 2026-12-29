//! The registered routes.

use std::{collections::HashMap, sync::Arc};

use http::Method;
use matchit::{Params, Router as Matcher};

use crate::{RouteError, handler::ErasedHandler, middleware::Middlewares};

// -------------------- Registered Routes --------------------

/// The handler of one pattern and method.
#[derive(Clone)]
pub(crate) struct RegisteredRoute {
    /// The registered route pattern.
    pub(crate) path: Arc<str>,

    /// The handler invoked when this route is matched.
    pub(crate) handler: Arc<dyn ErasedHandler>,

    /// Middleware applied around the handler, in registration order.
    pub(crate) middlewares: Middlewares,

    /// The endpoint's own body limit.
    pub(crate) body_limit: Option<usize>,
}

/// The routes of one pattern.
pub(crate) type MethodRoutes = HashMap<Method, RegisteredRoute>;

// -------------------- Route Table --------------------

/// Matches paths to patterns, and patterns to handlers.
#[derive(Clone, Default)]
pub(crate) struct RouteTable {
    /// The position in `routes` of each pattern.
    matcher: Matcher<usize>,

    /// The same positions, by the pattern itself. The matcher cannot tell
    /// whether a pattern is registered: looking up `/users/me` also finds
    /// `/users/{id}`.
    positions: HashMap<Arc<str>, usize>,

    routes: Vec<(Arc<str>, MethodRoutes)>,
}

impl RouteTable {
    /// Finds the routes of the pattern that matches a request path.
    pub(crate) fn find<'k, 'v>(
        &'k self,
        path: &'v str,
    ) -> Option<(&'k MethodRoutes, Params<'k, 'v>)> {
        let matched = self.matcher.at(path).ok()?;

        Some((&self.routes[*matched.value].1, matched.params))
    }

    /// Returns the pattern that matches a request path, whatever its method.
    pub(crate) fn pattern(&self, path: &str) -> Option<&Arc<str>> {
        let matched = self.matcher.at(path).ok()?;

        Some(&self.routes[*matched.value].0)
    }

    /// Adds a route for every method.
    ///
    /// Nothing is added if this fails, because a method is taken or because the
    /// pattern is invalid or ambiguous.
    pub(crate) fn insert(
        &mut self,
        methods: &[Method],
        route: &RegisteredRoute,
    ) -> Result<(), RouteError> {
        let position = match self.positions.get(&route.path) {
            Some(&position) => {
                let taken = &self.routes[position].1;
                if let Some(method) = methods.iter().find(|method| taken.contains_key(*method)) {
                    return Err(RouteError::DuplicateMethod {
                        path: route.path.to_string(),
                        method: method.clone(),
                    });
                }
                position
            }
            None => {
                let position = self.routes.len();
                self.matcher.insert(&*route.path, position)?;
                self.positions.insert(Arc::clone(&route.path), position);
                self.routes
                    .push((Arc::clone(&route.path), MethodRoutes::new()));
                position
            }
        };

        for method in methods {
            self.routes[position]
                .1
                .insert(method.clone(), route.clone());
        }

        Ok(())
    }

    /// Every route, in registration order of the patterns.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&Method, &RegisteredRoute)> {
        self.routes.iter().flat_map(|(_, methods)| methods)
    }
}

//! Maps and sets keyed by the identity of AST nodes.
//!
//! Most AST types neither hash nor compare by identity, and two equal
//! expressions written in different places are different nodes, so the
//! walker keys its per-node side tables by [`NodeHandle`]. These wrappers keep
//! the node reference beside each entry, so the walker can still iterate the
//! nodes it recorded.

use std::collections::HashMap;

use recursa::explorer::ExplorerNode;

use crate::analysis::NodeHandle;

/// A map from AST nodes, by identity, to values.
pub(super) struct NodeMap<'a, T: ?Sized, V> {
    entries: HashMap<NodeHandle, (&'a T, V)>,
}

impl<T: ?Sized, V> Default for NodeMap<'_, T, V> {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }
}

impl<'a, T: ExplorerNode + ?Sized, V> NodeMap<'a, T, V> {
    /// An empty map.
    pub(super) fn new() -> Self {
        Self::default()
    }

    /// Records `value` for `node`, returning the value it replaces.
    pub(super) fn insert(&mut self, node: &'a T, value: V) -> Option<V> {
        self.entries
            .insert(NodeHandle::from(node), (node, value))
            .map(|(_, old)| old)
    }

    /// The value recorded for `node`.
    pub(super) fn get(&self, node: &T) -> Option<&V> {
        self.entries
            .get(&NodeHandle::from(node))
            .map(|(_, value)| value)
    }

    /// Whether a value is recorded for `node`.
    pub(super) fn contains_key(&self, node: &T) -> bool {
        self.entries.contains_key(&NodeHandle::from(node))
    }

    /// Every node and its value, in no particular order.
    pub(super) fn iter(&self) -> impl Iterator<Item = (&'a T, &V)> + '_ {
        self.entries.values().map(|(node, value)| (*node, value))
    }
}

/// A set of AST nodes, by identity.
pub(super) struct NodeSet<'a, T: ?Sized> {
    nodes: NodeMap<'a, T, ()>,
}

impl<T: ?Sized> Default for NodeSet<'_, T> {
    fn default() -> Self {
        Self {
            nodes: NodeMap::default(),
        }
    }
}

impl<'a, T: ExplorerNode + ?Sized> NodeSet<'a, T> {
    /// An empty set.
    pub(super) fn new() -> Self {
        Self::default()
    }

    /// Adds `node`, returning whether it was absent.
    pub(super) fn insert(&mut self, node: &'a T) -> bool {
        self.nodes.insert(node, ()).is_none()
    }

    /// Whether the set holds `node`.
    pub(super) fn contains(&self, node: &T) -> bool {
        self.nodes.contains_key(node)
    }

    /// Every node, in no particular order.
    pub(super) fn iter(&self) -> impl Iterator<Item = &'a T> + '_ {
        self.nodes.iter().map(|(node, ())| node)
    }
}

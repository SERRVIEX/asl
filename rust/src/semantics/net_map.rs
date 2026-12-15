//! A map and a set that go over their entries in the order the C# runtime's `Dictionary` and `HashSet` do: the
//! order they were added in, an entry added after removals taking the place the last one removed left.
//!
//! The compiler goes over some of its tables to decide what it makes next (which instantiation, which function); in
//! that order, the C# and the Rust compilers make the same file for the same source, byte for byte. A `HashMap`'s
//! order differs from run to run.

use std::borrow::Borrow;
use std::collections::HashMap;
use std::hash::Hash;

/// A map in the C# `Dictionary`'s order.
#[derive(Clone, Debug)]
pub struct NetMap<K, V> {
    entries: Vec<Option<(K, V)>>,
    index: HashMap<K, usize>,
    free: Vec<usize>,
}

impl<K, V> Default for NetMap<K, V> {
    fn default() -> Self {
        NetMap { entries: Vec::new(), index: HashMap::new(), free: Vec::new() }
    }
}

impl<K: Hash + Eq + Clone, V> NetMap<K, V> {
    /// An empty map.
    pub fn new() -> Self {
        Self::default()
    }

    /// How many entries it has.
    pub fn len(&self) -> usize {
        self.index.len()
    }

    /// Whether it has none.
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// The value of a key.
    pub fn get<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        let at = *self.index.get(key)?;
        self.entries[at].as_ref().map(|(_, v)| v)
    }

    /// The value of a key, to change.
    pub fn get_mut<Q: Hash + Eq + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
    {
        let at = *self.index.get(key)?;
        self.entries[at].as_mut().map(|(_, v)| v)
    }

    /// Whether a key is in it.
    pub fn contains_key<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        self.index.contains_key(key)
    }

    /// Sets a key's value (in its place when it is there already); the value it had.
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        if let Some(&at) = self.index.get(&key) {
            let entry = self.entries[at].as_mut().expect("an indexed entry");
            return Some(std::mem::replace(&mut entry.1, value));
        }

        let at = match self.free.pop() {
            Some(at) => {
                self.entries[at] = Some((key.clone(), value));
                at
            }
            None => {
                self.entries.push(Some((key.clone(), value)));
                self.entries.len() - 1
            }
        };
        self.index.insert(key, at);
        None
    }

    /// The value of a key, made first when it is not there.
    pub fn get_or_insert_with(&mut self, key: K, make: impl FnOnce() -> V) -> &mut V {
        if !self.index.contains_key(&key) {
            self.insert(key.clone(), make());
        }

        let at = self.index[&key];
        &mut self.entries[at].as_mut().expect("an indexed entry").1
    }

    /// Takes a key out; its value.
    pub fn remove<Q: Hash + Eq + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        let at = self.index.remove(key)?;
        self.free.push(at);
        self.entries[at].take().map(|(_, v)| v)
    }

    /// Keeps the entries `keep` says to, removing the others in order (as C# removes a list of keys it went over).
    pub fn retain(&mut self, mut keep: impl FnMut(&K, &mut V) -> bool) {
        for at in 0..self.entries.len() {
            let gone = match &mut self.entries[at] {
                Some((k, v)) => !keep(k, v),
                None => false,
            };
            if gone {
                let (k, _) = self.entries[at].take().expect("an entry");
                self.index.remove(&k);
                self.free.push(at);
            }
        }
    }

    /// Everything taken out.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.index.clear();
        self.free.clear();
    }

    /// The entries, in order.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.entries.iter().filter_map(|e| e.as_ref().map(|(k, v)| (k, v)))
    }

    /// The keys, in order.
    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.iter().map(|(k, _)| k)
    }

    /// The values, in order.
    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.iter().map(|(_, v)| v)
    }
}

impl<K: Hash + Eq + Clone, V> FromIterator<(K, V)> for NetMap<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(items: I) -> Self {
        let mut map = NetMap::new();
        for (k, v) in items {
            map.insert(k, v);
        }

        map
    }
}

/// A set in the C# `HashSet`'s order.
#[derive(Clone, Debug)]
pub struct NetSet<T> {
    map: NetMap<T, ()>,
}

impl<T> Default for NetSet<T> {
    fn default() -> Self {
        NetSet { map: NetMap::default() }
    }
}

impl<T: Hash + Eq + Clone> NetSet<T> {
    /// An empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// How many it holds.
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// Whether it holds none.
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Adds one; whether it was not there.
    pub fn insert(&mut self, item: T) -> bool {
        if self.map.contains_key(&item) {
            return false;
        }

        self.map.insert(item, ());
        true
    }

    /// Whether one is there.
    pub fn contains<Q: Hash + Eq + ?Sized>(&self, item: &Q) -> bool
    where
        T: Borrow<Q>,
    {
        self.map.contains_key(item)
    }

    /// Takes one out; whether it was there.
    pub fn remove<Q: Hash + Eq + ?Sized>(&mut self, item: &Q) -> bool
    where
        T: Borrow<Q>,
    {
        self.map.remove(item).is_some()
    }

    /// Everything taken out.
    pub fn clear(&mut self) {
        self.map.clear();
    }

    /// What it holds, in order.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.map.keys()
    }
}

impl<'a, T: Hash + Eq + Clone> IntoIterator for &'a NetSet<T> {
    type Item = &'a T;
    type IntoIter = Box<dyn Iterator<Item = &'a T> + 'a>;

    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.iter())
    }
}

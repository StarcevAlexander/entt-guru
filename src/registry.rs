//! EnTT-style entity-component registry: recycled entity ids, typed
//! sparse-set component pools, multi-component views, exclusions and an
//! entity hierarchy. Zero dependencies.

use std::any::{Any, TypeId};
use std::collections::BTreeMap;

/// Raw entity index.
pub type Entity = u32;

/// Sentinel index for "no entity".
pub const NULL_ENTITY: Entity = u32::MAX;

/// An entity handle: index plus recycling generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityId {
    /// The slot in the registry.
    pub index: u32,
    /// Increments on recycle; stale ids become invalid.
    pub generation: u32,
}

impl EntityId {
    /// Builds an id from parts.
    pub fn new(index: u32, generation: u32) -> Self {
        Self { index, generation }
    }

    /// The index part.
    pub fn raw(&self) -> u32 {
        self.index
    }
}

/// Sparse-to-dense index of entity slots.
#[derive(Clone)]
pub struct SparseSet {
    dense_entities: Vec<u32>,
    sparse: BTreeMap<u32, usize>,
}

impl SparseSet {
    /// An empty set.
    /// An empty registry.
    pub fn new() -> Self {
        Self {
            dense_entities: Vec::new(),
            sparse: BTreeMap::new(),
        }
    }

    /// Whether `index` is present.
    pub fn contains(&self, index: u32) -> bool {
        self.sparse.contains_key(&index)
    }

    /// Adds `index`; no-op if present.
    pub fn insert(&mut self, index: u32) {
        if self.contains(index) {
            return;
        }
        self.sparse.insert(index, self.dense_entities.len());
        self.dense_entities.push(index);
    }

    /// Removes via swap; `false` if absent.
    pub fn remove(&mut self, index: u32) -> bool {
        let Some(position) = self.sparse.remove(&index) else {
            return false;
        };
        let last = self.dense_entities.len() - 1;
        let moved = self.dense_entities[last];
        self.dense_entities[position] = moved;
        self.dense_entities.pop();
        if position < self.dense_entities.len() {
            self.sparse.insert(moved, position);
        }
        true
    }

    /// Number of indices.
    pub fn len(&self) -> usize {
        self.dense_entities.len()
    }

    /// Whether the set is empty.
    pub fn is_empty(&self) -> bool {
        self.dense_entities.is_empty()
    }

    /// The dense entity list.
    pub fn entities(&self) -> &[u32] {
        &self.dense_entities
    }

    /// Removes everything.
    pub fn clear(&mut self) {
        self.dense_entities.clear();
        self.sparse.clear();
    }
}

impl Default for SparseSet {
    fn default() -> Self {
        Self::new()
    }
}

struct ComponentPool {
    storage: SparseSet,
    components: Vec<Box<dyn Any + Send + Sync>>,
}

impl ComponentPool {
    fn new() -> Self {
        Self {
            storage: SparseSet::new(),
            components: Vec::new(),
        }
    }

    fn insert<T: Any + Send + Sync>(&mut self, index: u32, component: T) {
        self.storage.insert(index);
        self.components.push(Box::new(component));
    }

    fn get<T: Any + Send + Sync>(&self, index: u32) -> Option<&T> {
        let position = *self.storage.sparse.get(&index)?;
        self.components
            .get(position)
            .and_then(|boxed| boxed.downcast_ref::<T>())
    }

    fn get_mut<T: Any + Send + Sync>(&mut self, index: u32) -> Option<&mut T> {
        let position = *self.storage.sparse.get(&index)?;
        self.components
            .get_mut(position)
            .and_then(|boxed| boxed.downcast_mut::<T>())
    }

    fn remove(&mut self, index: u32) -> bool {
        if !self.storage.contains(index) {
            return false;
        }
        let position = *self.storage.sparse.get(&index).expect("checked above");
        self.components.swap_remove(position);
        self.storage.remove(index);
        true
    }

    fn has<T: Any + Send + Sync>(&self, index: u32) -> bool {
        self.storage.contains(index)
            && self
                .components
                .get(*self.storage.sparse.get(&index).unwrap_or(&usize::MAX))
                .is_some_and(|boxed| boxed.is::<T>())
    }
}

/// EnTT-style ECS registry: entities, typed component pools, views and hierarchies.
#[derive(Default)]
pub struct Registry {
    entities: Vec<u32>,
    free: Vec<u32>,
    generations: BTreeMap<u32, u32>,
    pools: BTreeMap<TypeId, ComponentPool>,
    children: BTreeMap<Entity, Vec<Entity>>,
    parents: BTreeMap<Entity, Entity>,
}

impl Registry {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an entity, recycling destroyed slots with a new generation.
    pub fn create(&mut self) -> EntityId {
        if let Some(index) = self.free.pop() {
            let generation = self.generations.entry(index).or_insert(0);
            *generation += 1;
            return EntityId::new(index, *generation);
        }
        let index = self.entities.len() as u32;
        self.entities.push(index);
        self.generations.insert(index, 0);
        EntityId::new(index, 0)
    }

    /// Whether the id is current (index and generation match).
    pub fn alive(&self, entity: EntityId) -> bool {
        self.generations
            .get(&entity.index)
            .map(|generation| *generation == entity.generation)
            .unwrap_or(false)
    }

    /// Destroys the entity and strips its components.
    pub fn destroy(&mut self, entity: EntityId) -> bool {
        if !self.alive(entity) {
            return false;
        }
        if let Some(children_snapshot) = self.children.remove(&entity.raw()) {
            for child in &children_snapshot {
                self.parents.remove(child);
            }
        }
        if let Some(parent) = self.parents.remove(&entity.raw())
            && let Some(siblings) = self.children.get_mut(&parent)
        {
            siblings.retain(|child| *child != entity.raw());
        }
        for pool in self.pools.values_mut() {
            pool.storage.remove(entity.index);
        }
        self.generations
            .insert(entity.index, self.generations[&entity.index] + 1);
        self.free.push(entity.index);
        true
    }

    /// Attaches `component`, replacing any previous value of that type.
    pub fn emplace<T: Any + Send + Sync>(&mut self, entity: EntityId, component: T) -> &mut T {
        assert!(self.alive(entity), "entity is destroyed");
        let pool = self
            .pools
            .entry(std::any::TypeId::of::<T>())
            .or_insert_with(ComponentPool::new);
        pool.insert(entity.index, component);
        pool.get_mut::<T>(entity.index).expect("just inserted")
    }

    /// The component of type `T`, if attached.
    pub fn get<T: Any + Send + Sync>(&self, entity: EntityId) -> Option<&T> {
        if !self.alive(entity) {
            return None;
        }
        self.pools
            .get(&std::any::TypeId::of::<T>())?
            .get::<T>(entity.index)
    }

    /// Mutable component of type `T`.
    pub fn get_mut<T: Any + Send + Sync>(&mut self, entity: EntityId) -> Option<&mut T> {
        if !self.alive(entity) {
            return None;
        }
        self.pools
            .get_mut(&std::any::TypeId::of::<T>())?
            .get_mut::<T>(entity.index)
    }

    /// Detaches component `T`; `false` if absent.
    pub fn remove<T: Any + Send + Sync>(&mut self, entity: EntityId) -> bool {
        if !self.alive(entity) {
            return false;
        }
        self.pools
            .get_mut(&std::any::TypeId::of::<T>())
            .map(|pool| pool.remove(entity.index))
            .unwrap_or(false)
    }

    /// Whether component `T` is attached.
    pub fn has<T: Any + Send + Sync>(&self, entity: EntityId) -> bool {
        if !self.alive(entity) {
            return false;
        }
        self.pools
            .get(&std::any::TypeId::of::<T>())
            .map(|pool| pool.has::<T>(entity.index))
            .unwrap_or(false)
    }

    /// Visits every entity carrying `T`.
    pub fn each<T: Any + Send + Sync>(&self, mut visit: impl FnMut(EntityId, &T)) {
        let Some(pool) = self.pools.get(&std::any::TypeId::of::<T>()) else {
            return;
        };
        for index in pool.storage.entities() {
            let generation = self.generations.get(index).copied().unwrap_or(0);
            let entity = EntityId::new(*index, generation);
            if let Some(component) = pool.get::<T>(*index) {
                visit(entity, component);
            }
        }
    }

    /// Visits every entity carrying `T`, mutably.
    pub fn each_mut<T: Any + Send + Sync>(&mut self, mut visit: impl FnMut(EntityId, &mut T)) {
        let type_id = std::any::TypeId::of::<T>();
        let indices: Vec<u32> = self
            .pools
            .get(&type_id)
            .map(|pool| pool.storage.entities().to_vec())
            .unwrap_or_default();
        for index in indices {
            let generation = self.generations.get(&index).copied().unwrap_or(0);
            let entity = EntityId::new(index, generation);
            if let Some(component) = self
                .pools
                .get_mut(&type_id)
                .expect("pool existed above")
                .get_mut::<T>(index)
            {
                visit(entity, component);
            }
        }
    }

    /// Visits entities carrying both `A` and `B`.
    pub fn view2<A: Any + Send + Sync, B: Any + Send + Sync>(
        &self,
        mut visit: impl FnMut(EntityId, &A, &B),
    ) {
        let Some(pool_a) = self.pools.get(&std::any::TypeId::of::<A>()) else {
            return;
        };
        let Some(pool_b) = self.pools.get(&std::any::TypeId::of::<B>()) else {
            return;
        };
        for index in pool_a.storage.entities() {
            if !pool_b.storage.contains(*index) {
                continue;
            }
            let (Some(a), Some(b)) = (pool_a.get::<A>(*index), pool_b.get::<B>(*index)) else {
                continue;
            };
            let generation = self.generations.get(index).copied().unwrap_or(0);
            visit(EntityId::new(*index, generation), a, b);
        }
    }

    /// Visits entities carrying `A`, `B` and `C`.
    pub fn view3<A: Any + Send + Sync, B: Any + Send + Sync, C: Any + Send + Sync>(
        &self,
        mut visit: impl FnMut(EntityId, &A, &B, &C),
    ) {
        let Some(pool_a) = self.pools.get(&std::any::TypeId::of::<A>()) else {
            return;
        };
        let Some(pool_b) = self.pools.get(&std::any::TypeId::of::<B>()) else {
            return;
        };
        let Some(pool_c) = self.pools.get(&std::any::TypeId::of::<C>()) else {
            return;
        };
        for index in pool_a.storage.entities() {
            if !pool_b.storage.contains(*index) || !pool_c.storage.contains(*index) {
                continue;
            }
            let (Some(a), Some(b), Some(c)) = (
                pool_a.get::<A>(*index),
                pool_b.get::<B>(*index),
                pool_c.get::<C>(*index),
            ) else {
                continue;
            };
            let generation = self.generations.get(index).copied().unwrap_or(0);
            visit(EntityId::new(*index, generation), a, b, c);
        }
    }

    /// Visits entities carrying `A` but NOT `B`.
    pub fn exclude<A: Any + Send + Sync, B: Any + Send + Sync>(
        &self,
        mut visit: impl FnMut(EntityId, &A),
    ) {
        let Some(pool_a) = self.pools.get(&std::any::TypeId::of::<A>()) else {
            return;
        };
        let pool_b = self
            .pools
            .get(&std::any::TypeId::of::<B>())
            .map(|pool| pool.storage.clone())
            .unwrap_or_default();
        for index in pool_a.storage.entities() {
            if pool_b.contains(*index) {
                continue;
            }
            let Some(a) = pool_a.get::<A>(*index) else {
                continue;
            };
            let generation = self.generations.get(index).copied().unwrap_or(0);
            visit(EntityId::new(*index, generation), a);
        }
    }

    /// Makes `child` a child of `parent`.
    pub fn adopt(&mut self, parent: EntityId, child: EntityId) {
        assert!(
            self.alive(parent) && self.alive(child),
            "entity is destroyed"
        );
        assert!(parent.raw() != child.raw(), "cannot adopt itself");
        if let Some(previous) = self.parents.remove(&child.raw())
            && let Some(siblings) = self.children.get_mut(&previous)
        {
            siblings.retain(|existing| *existing != child.raw());
        }
        self.parents.insert(child.raw(), parent.raw());
        self.children
            .entry(parent.raw())
            .or_default()
            .push(child.raw());
    }

    /// Detaches `child` from its parent.
    pub fn orphan(&mut self, child: EntityId) {
        if let Some(parent) = self.parents.remove(&child.raw())
            && let Some(siblings) = self.children.get_mut(&parent)
        {
            siblings.retain(|existing| *existing != child.raw());
        }
    }

    /// The parent of `child`, if any.
    pub fn parent(&self, child: EntityId) -> Option<EntityId> {
        let parent = *self.parents.get(&child.raw())?;
        let generation = self.generations.get(&parent).copied().unwrap_or(0);
        Some(EntityId::new(parent, generation))
    }

    /// The children of `parent` in attach order.
    pub fn children(&self, parent: EntityId) -> Vec<EntityId> {
        self.children
            .get(&parent.raw())
            .map(|children| {
                children
                    .iter()
                    .map(|index| {
                        EntityId::new(*index, self.generations.get(index).copied().unwrap_or(0))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

# entt-guru

**EnTT-style entity-component system for Rust** — sparse-set component storage, typed single-component and multi-component views (2 and 3 components), exclude filters, generational entities with safe recycling and a parent-child hierarchy with automatic detach on destroy. Zero dependencies.

The storage follows EnTT's design: one sparse map per component pool pointing into a dense array, giving O(1) insertion, lookup and swap-remove, with iteration over the dense array being cache-friendly.

For games, simulations and data-oriented pipelines in Rust that want EnTT's ECS shape without a framework.

## Install

```toml
[dependencies]
entt-guru = "0.1"
```

The crate has no dependencies.

## Usage

```rust
use entt_guru::Registry;

#[derive(Clone, PartialEq)]
struct Position { x: f32, y: f32 }

#[derive(Clone, PartialEq)]
struct Velocity { dx: f32, dy: f32 }

let mut registry = Registry::new();
let entity = registry.create();
registry.emplace(entity, Position { x: 0.0, y: 0.0 });
registry.emplace(entity, Velocity { dx: 1.0, dy: 2.0 });

registry.view2::<Position, Velocity>(|_entity, position, velocity| {
    position.x += velocity.dx;
    position.y += velocity.dy;
});
```

## Entities and generations

`create` returns an `EntityId { index, generation }`; destroying bumps the generation and recycles the index, so a stale handle can never silently address a new entity — `registry.alive(stale)` returns `false` and every accessor checks it.

## Views

- `each::<T>` / `each_mut::<T>` visit every entity owning `T`.
- `view2::<A, B>` and `view3::<A, B, C>` intersect pools, visiting entities owning all of the components with mutable access.
- `exclude::<A, B>` visits entities owning `A` but not `B` (EnTT's `view.exclude`).

## Hierarchy

`adopt(parent, child)` links entities; a child is automatically detached from its previous parent, and destroying an entity detaches its children. `parent` and `children` read the current relations.

## What is verified

| Layer       | Fixture                                  | Compared                                |
| ----------- | ---------------------------------------- | --------------------------------------- |
| Lifecycle   | create/destroy/recycle                   | generations reject stale handles        |
| Components  | typed get/get_mut/remove/has             | isolation between component types       |
| Views       | 2- and 3-component intersection, exclude | exact visiting sets, mutable iteration  |
| Hierarchy   | adopt/orphan/destroy chains              | parent-child bookkeeping                |

## Differences from EnTT

- **No groups or owning groups.** Free views intersect pools on demand.
- **No signal/sinking machinery.** `Registry` is a plain structure without callbacks.
- **No compile-time component lists.** Components are identified by `TypeId` at runtime.

## License

MIT OR Apache-2.0

Independent implementation inspired by EnTT; not affiliated with Michele Caini or the EnTT contributors.

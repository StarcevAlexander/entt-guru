use entt_guru::{EntityId, Registry};

#[derive(Debug, Clone, PartialEq)]
struct Position {
    x: f32,
    y: f32,
}

#[derive(Debug, Clone, PartialEq)]
struct Velocity {
    dx: f32,
    dy: f32,
}

#[derive(Debug, Clone, PartialEq)]
struct Tag(String);

#[test]
fn create_destroy_and_generations() {
    let mut registry = Registry::new();
    let entity = registry.create();
    assert!(registry.alive(entity));
    assert!(registry.destroy(entity));
    assert!(!registry.alive(entity));
    assert!(!registry.destroy(entity));

    let recycled = registry.create();
    assert_eq!(recycled.index, entity.index);
    assert_ne!(recycled.generation, entity.generation);
    assert!(!registry.alive(EntityId::new(entity.index, 0)));
    assert!(registry.alive(recycled));
}

#[test]
fn components_are_typed_and_isolated() {
    let mut registry = Registry::new();
    let entity = registry.create();
    registry.emplace(entity, Position { x: 1.0, y: 2.0 });
    registry.emplace(entity, Velocity { dx: 0.5, dy: -0.5 });

    assert_eq!(
        registry.get::<Position>(entity),
        Some(&Position { x: 1.0, y: 2.0 })
    );
    assert_eq!(
        registry.get::<Velocity>(entity),
        Some(&Velocity { dx: 0.5, dy: -0.5 })
    );
    assert!(registry.get::<Tag>(entity).is_none());

    let position = registry.get_mut::<Position>(entity).unwrap();
    position.x = 10.0;
    assert_eq!(registry.get::<Position>(entity).unwrap().x, 10.0);

    assert!(registry.remove::<Velocity>(entity));
    assert!(!registry.has::<Velocity>(entity));
}

#[test]
fn each_visits_only_own_components() {
    let mut registry = Registry::new();
    let first = registry.create();
    let second = registry.create();
    let third = registry.create();
    registry.emplace(first, Tag(String::from("one")));
    registry.emplace(second, Tag(String::from("two")));
    registry.emplace(third, Position { x: 0.0, y: 0.0 });

    let mut seen = Vec::new();
    registry.each::<Tag>(|entity, tag| seen.push((entity.raw(), tag.0.clone())));
    seen.sort();
    assert_eq!(
        seen,
        vec![
            (first.raw(), "one".to_string()),
            (second.raw(), "two".to_string())
        ]
    );

    let mut count = 0;
    registry.each_mut::<Position>(|_entity, position| {
        position.y = 5.0;
        count += 1;
    });
    assert_eq!(count, 1);
}

#[test]
fn view2_intersects_two_pools() {
    let mut registry = Registry::new();
    let both = registry.create();
    let only_position = registry.create();
    let only_velocity = registry.create();
    registry.emplace(both, Position { x: 1.0, y: 1.0 });
    registry.emplace(both, Velocity { dx: 2.0, dy: 2.0 });
    registry.emplace(only_position, Position { x: 9.0, y: 9.0 });
    registry.emplace(only_velocity, Velocity { dx: 9.0, dy: 9.0 });

    let mut visited = Vec::new();
    registry.view2::<Position, Velocity>(|entity, position, velocity| {
        visited.push((entity.raw(), position.x, velocity.dx));
    });
    assert_eq!(visited, vec![(both.raw(), 1.0, 2.0)]);

    let mut visited_sum = 0.0f32;
    let mut moved = 0;
    registry.view2::<Position, Velocity>(|_entity, position, velocity| {
        visited_sum += position.x + velocity.dx;
        moved += 1;
    });
    assert_eq!(moved, 1);
    assert!((visited_sum - 3.0).abs() < 1e-6);
}

#[test]
fn view3_intersects_three_pools() {
    let mut registry = Registry::new();
    let full = registry.create();
    let partial = registry.create();
    registry.emplace(full, Position { x: 1.0, y: 1.0 });
    registry.emplace(full, Velocity { dx: 1.0, dy: 1.0 });
    registry.emplace(full, Tag(String::from("full")));
    registry.emplace(partial, Position { x: 5.0, y: 5.0 });
    registry.emplace(partial, Velocity { dx: 5.0, dy: 5.0 });

    let mut visited = Vec::new();
    registry.view3::<Position, Velocity, Tag>(|entity, _position, _velocity, tag| {
        visited.push((entity.raw(), tag.0.clone()));
    });
    assert_eq!(visited, vec![(full.raw(), "full".to_string())]);
}

#[test]
fn exclude_visits_without_component() {
    let mut registry = Registry::new();
    let clean = registry.create();
    let poisoned = registry.create();
    registry.emplace(clean, Tag(String::from("clean")));
    registry.emplace(poisoned, Tag(String::from("poisoned")));
    registry.emplace(poisoned, Velocity { dx: 1.0, dy: 1.0 });

    let mut visited = Vec::new();
    registry.exclude::<Tag, Velocity>(|entity, tag| visited.push((entity.raw(), tag.0.clone())));
    assert_eq!(visited, vec![(clean.raw(), "clean".to_string())]);
}

#[test]
fn hierarchy_adopts_orphans_and_destroys_children() {
    let mut registry = Registry::new();
    let parent = registry.create();
    let child = registry.create();
    let grandchild = registry.create();

    registry.adopt(parent, child);
    registry.adopt(child, grandchild);
    assert_eq!(registry.parent(grandchild), Some(child));
    assert_eq!(
        registry
            .children(child)
            .iter()
            .map(|entity| entity.raw())
            .collect::<Vec<_>>(),
        vec![grandchild.raw()]
    );

    registry.adopt(parent, child);
    assert_eq!(registry.children(parent).len(), 1);

    registry.orphan(child);
    assert_eq!(registry.parent(child), None);
    assert!(registry.children(parent).is_empty());

    registry.adopt(parent, child);
    registry.destroy(child);
    assert_eq!(registry.parent(grandchild), None);
    assert!(registry.children(parent).is_empty());
}

#[test]
fn destroy_removes_all_components() {
    let mut registry = Registry::new();
    let entity = registry.create();
    registry.emplace(entity, Position { x: 1.0, y: 1.0 });
    registry.emplace(entity, Tag(String::from("temp")));
    registry.destroy(entity);
    let recycled = registry.create();
    assert_eq!(recycled.index, entity.index);
    assert!(registry.get::<Position>(recycled).is_none());
    assert!(registry.get::<Tag>(recycled).is_none());
}

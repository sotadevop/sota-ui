//! What happens when an icon is dragged along the bar: move it, put it in a group, or make a new
//! group out of two apps.

use crate::config::{Group, GroupIcon, Item};
use crate::layout::{Layout, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drop {
    /// Onto another icon: into that group, or a new group with that app.
    Onto(usize),
    /// Between icons, in front of the item with this index.
    Before(usize),
    /// Back where it came from, or somewhere else on the screen.
    Nothing,
}

/// Where the icon would land. `x`/`y` is the centre of the dragged icon in bar coordinates.
/// `items` are the pinned ones; running apps that are not pinned come after them on the bar.
/// `from` is the dragged icon's place on the bar, or `None` for a file from another window.
pub fn aim(layout: &Layout, items: &[Item], from: Option<usize>, x: f32, y: f32) -> Drop {
    let slots = &layout.items[..items.len().min(layout.items.len())];
    if y < -120.0 * layout.scale || y > layout.height * 2.0 {
        return Drop::Nothing;
    }
    // Groups cannot go into groups, so they only ever move.
    let is_app = !from.is_some_and(|f| matches!(items.get(f), Some(Item::Group(_))));
    if is_app && let Some(on) = near(slots, x, 22.0 * layout.scale).filter(|&i| Some(i) != from) {
        return Drop::Onto(on);
    }
    let before = slots.iter().take_while(|r| r.center_x() < x).count();
    let in_place = from.is_some_and(|f| f < items.len() && (before == f || before == f + 1));
    if in_place { Drop::Nothing } else { Drop::Before(before) }
}

fn near(slots: &[Rect], x: f32, distance: f32) -> Option<usize> {
    slots.iter().position(|r| (r.center_x() - x).abs() <= distance)
}

/// Carries out a drop. `dragged` is the item itself, which may be a running app that was not
/// pinned until now; `from` is its place among the pinned items, if it has one.
/// Returns the place of the group the app went into, if it did.
pub fn apply(items: &mut Vec<Item>, dragged: Item, from: Option<usize>, drop: Drop) -> Option<usize> {
    let shift = |target: usize| if from.is_some_and(|f| f < target) { target - 1 } else { target };
    match (drop, dragged) {
        (Drop::Onto(on), Item::App(app)) => {
            match items.get_mut(on)? {
                Item::Group(group) => {
                    if !group.apps.iter().any(|a| a.target.eq_ignore_ascii_case(&app.target)) {
                        group.apps.push(app);
                    }
                }
                slot @ Item::App(_) => {
                    let Item::App(other) = slot.clone() else { unreachable!() };
                    *slot = Item::Group(Group { name: "New group".into(), apps: vec![other, app], icon: GroupIcon::Apps });
                }
            }
            if let Some(from) = from {
                items.remove(from);
            }
            Some(shift(on))
        }
        (Drop::Before(before), item) => {
            if let Some(from) = from {
                items.remove(from);
            }
            items.insert(shift(before).min(items.len()), item);
            None
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{App, BarLayout};

    fn app(name: &str) -> Item {
        Item::App(App { name: name.into(), target: name.into() })
    }
    fn names(items: &[Item]) -> String {
        items
            .iter()
            .map(|i| match i {
                Item::App(a) => a.name.clone(),
                Item::Group(g) => format!("[{}]", g.apps.iter().map(|a| a.name.as_str()).collect::<String>()),
            })
            .collect()
    }
    fn bar(list: &str) -> Vec<Item> {
        list.chars().map(|c| app(&c.to_string())).collect()
    }

    #[test]
    fn aims() {
        let l = Layout::new(BarLayout::OneBar, 5, &[], (100.0, 96.0), 3000.0);
        let items = bar("abcd"); // the fifth is running but not pinned
        let c = |i: usize| l.items[i].center_x();
        assert_eq!(aim(&l, &items, Some(0), c(2), 30.0), Drop::Onto(2));
        assert_eq!(aim(&l, &items, Some(0), c(2) + 33.0, 30.0), Drop::Before(3));
        assert_eq!(aim(&l, &items, Some(0), c(0) + 33.0, 30.0), Drop::Nothing);
        assert_eq!(aim(&l, &items, Some(3), c(0) - 33.0, 30.0), Drop::Before(0));
        assert_eq!(aim(&l, &items, Some(0), c(2), -300.0), Drop::Nothing);
        assert_eq!(aim(&l, &items, Some(4), c(4), 30.0), Drop::Before(4)); // letting go in place pins it
        assert_eq!(aim(&l, &items, Some(0), c(4), 30.0), Drop::Before(4)); // cannot join an unpinned app
        assert_eq!(aim(&l, &[], None, 10.0, 10.0), Drop::Before(0)); // the first pin
        assert_eq!(aim(&l, &items, None, c(1), 30.0), Drop::Onto(1)); // a file from the desktop
    }

    #[test]
    fn groups_only_move() {
        let l = Layout::new(BarLayout::OneBar, 3, &[], (100.0, 96.0), 3000.0);
        let mut items = bar("abc");
        apply(&mut items, app("a"), Some(0), Drop::Onto(1));
        assert_eq!(names(&items), "[ba]c");
        assert_eq!(aim(&l, &items, Some(0), l.items[1].center_x() + 5.0, 30.0), Drop::Before(2));
    }

    #[test]
    fn moves() {
        for (from, before, want) in [(0, 3, "bcad"), (3, 0, "dabc"), (1, 4, "acdb"), (2, 1, "acbd")] {
            let mut items = bar("abcd");
            let dragged = items[from].clone();
            assert_eq!(apply(&mut items, dragged, Some(from), Drop::Before(before)), None);
            assert_eq!(names(&items), want);
        }
    }

    #[test]
    fn makes_and_fills_groups() {
        let mut items = bar("abcd");
        assert_eq!(apply(&mut items, app("a"), Some(0), Drop::Onto(2)), Some(1));
        assert_eq!(names(&items), "b[ca]d");
        assert_eq!(apply(&mut items, app("d"), Some(2), Drop::Onto(1)), Some(1));
        assert_eq!(names(&items), "b[cad]");
        assert_eq!(apply(&mut items, app("x"), None, Drop::Onto(1)), Some(1)); // was not pinned
        assert_eq!(apply(&mut items, app("x"), None, Drop::Onto(1)), Some(1)); // no doubles
        assert_eq!(names(&items), "b[cadx]");
        apply(&mut items, app("y"), None, Drop::Before(9));
        assert_eq!(names(&items), "b[cadx]y");
        apply(&mut items, app("b"), Some(0), Drop::Nothing);
        assert_eq!(names(&items), "b[cadx]y");
    }
}

//! Where the desktop widgets go, so that none covers another. Only numbers: no windows.

use std::cmp::Reverse;

use crate::settings::{Settings, Spot as Rect};
use crate::widgets::Slot;

/// Space around a widget that had to move, at 96 DPI.
pub const GAP: i32 = 14;
const MARGIN: i32 = 20;
/// Widgets no further apart than this are lined up together, at 96 DPI.
const GROUP_DISTANCE: i32 = 64;

/// Without an arrangement by the user: from the top right corner of the main monitor, left to right.
const DEFAULT_COLUMNS: [&[Slot]; 3] = [&[Slot::Disk], &[Slot::Cost, Slot::Ram, Slot::Network], &[Slot::Cpu, Slot::Gpu]];

/// Moving across the line in which the widgets stand costs more than moving along it, so a column
/// stays a column and a row stays a row.
const CROSS_AXIS_COST: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

impl Size {
    pub const fn new(width: i32, height: i32) -> Self {
        Self { width, height }
    }

    pub fn scaled(self, scale: f32) -> Self {
        Self { width: scaled(self.width, scale), height: scaled(self.height, scale) }
    }
}

fn scaled(value: i32, scale: f32) -> i32 {
    (value as f32 * scale).round_ties_even() as i32
}

impl Rect {
    pub fn at(point: Point, size: Size) -> Self {
        Self { x: point.x, y: point.y, width: size.width, height: size.height }
    }

    pub fn location(&self) -> Point {
        Point { x: self.x, y: self.y }
    }

    pub fn size(&self) -> Size {
        Size::new(self.width, self.height)
    }

    pub fn right(&self) -> i32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.height
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        other.x < self.right() && self.x < other.right() && other.y < self.bottom() && self.y < other.bottom()
    }

    pub fn contains(&self, other: &Rect) -> bool {
        self.x <= other.x && other.right() <= self.right() && self.y <= other.y && other.bottom() <= self.bottom()
    }

    fn inflated(&self, by: i32) -> Self {
        Self { x: self.x - by, y: self.y - by, width: self.width + 2 * by, height: self.height + 2 * by }
    }

    fn union(self, other: Rect) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let (right, bottom) = (self.right().max(other.right()), self.bottom().max(other.bottom()));
        Self { x, y, width: right - x, height: bottom - y }
    }

    /// Moved into `area`; to its top left corner when it is too large.
    pub fn clamped(self, area: &Rect) -> Self {
        let x = self.x.clamp(area.x, area.x.max(area.right() - self.width));
        let y = self.y.clamp(area.y, area.y.max(area.bottom() - self.height));
        Self { x, y, ..self }
    }
}

/// One monitor: where it is, the part that widgets may use, and its scale (1 = 96 DPI).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub bounds: Rect,
    pub working: Rect,
    pub scale: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub slot: Slot,
    /// At 96 DPI.
    pub base_size: Size,
    /// Where the user dragged it to. Nothing to line it up automatically.
    pub saved: Option<Point>,
    /// It keeps exactly these bounds, and the others go around it.
    pub pinned: Option<Rect>,
}

#[derive(Clone, Copy)]
struct Home {
    item: Item,
    area: Area,
    rect: Rect,
}

/// The place of every widget. `areas` are all monitors, the main one first. `arrangement` is the
/// user's latest one, possibly made in another style: widgets without a spot of their own keep its
/// groups, columns and order.
pub fn arrange(items: &[Item], areas: &[Area], arrangement: &[(Slot, Rect)]) -> Vec<(Slot, Rect)> {
    if areas.is_empty() {
        return Vec::new();
    }
    let mut result: Vec<(Slot, Rect)> = items.iter().filter_map(|i| Some((i.slot, i.pinned?))).collect();
    let mut placed: Vec<Rect> = result.iter().map(|(_, rect)| *rect).collect();

    let free = || items.iter().filter(|i| i.pinned.is_none());
    let lined_up = if free().any(|i| i.saved.is_none()) { line_up(items, areas, arrangement) } else { Vec::new() };
    let homes: Vec<Home> = free().map(|item| home(item, areas, &lined_up)).collect();

    // Spots that the user chose come before automatic ones. Among each of them, widgets that are in
    // nobody's way keep their spot; the rest is fitted around them from the top down.
    for is_automatic in [false, true] {
        let group: Vec<&Home> = homes.iter().filter(|h| h.item.saved.is_none() == is_automatic).collect();
        let is_in_the_way = |h: &Home| group.iter().any(|o| o.item.slot != h.item.slot && o.rect.intersects(&h.rect));
        let mut ordered = group.clone();
        ordered.sort_by_key(|h| (is_in_the_way(h), h.rect.y, h.rect.x, h.item.slot));
        for home in ordered {
            let rect = find_spot(home, &homes, &placed, areas);
            result.push((home.item.slot, rect));
            placed.push(rect);
        }
    }
    result
}

fn home(item: &Item, areas: &[Area], lined_up: &[(Slot, Area, Rect)]) -> Home {
    let (area, rect) = match item.saved {
        Some(saved) => {
            let area = nearest_area(saved, areas);
            (area, Rect::at(saved, item.base_size.scaled(area.scale)))
        }
        None => {
            let place = lined_up.iter().find(|(slot, ..)| *slot == item.slot);
            place.map(|(_, area, rect)| (*area, *rect)).expect("every widget is lined up")
        }
    };
    Home { item: *item, area, rect: rect.clamped(&area.working) }
}

fn nearest_area(point: Point, areas: &[Area]) -> Area {
    *areas.iter().min_by_key(|a| distance_squared(point, &a.bounds)).expect("at least one monitor")
}

fn distance_squared(p: Point, r: &Rect) -> i64 {
    let outside = |low: i32, value: i32, high: i32| i64::from((low - value).max(value - (high - 1)).max(0));
    let (dx, dy) = (outside(r.x, p.x, r.right()), outside(r.y, p.y, r.bottom()));
    dx * dx + dy * dy
}

/// Widgets that stand together.
struct Group {
    area: Area,
    /// The space that they took up.
    space: Rect,
    /// The edges of the screen that they keep to.
    from_right: bool,
    from_bottom: bool,
    /// From left to right.
    columns: Vec<Vec<Slot>>,
}

/// Lines the widgets up in columns with equal gaps. Groups may still cover each other when they
/// grow; [`find_spot`] sorts that out.
fn line_up(items: &[Item], areas: &[Area], arrangement: &[(Slot, Rect)]) -> Vec<(Slot, Area, Rect)> {
    let has = |slot: &Slot| items.iter().any(|i| i.slot == *slot);
    let mut groups = find_groups(arrangement, areas);
    for group in &mut groups {
        group.columns.iter_mut().for_each(|column| column.retain(has));
        group.columns.retain(|column| !column.is_empty());
    }
    groups.retain(|group| !group.columns.is_empty());

    if groups.is_empty() {
        let area = areas[0];
        let margin = scaled(MARGIN, area.scale);
        let corner = Point { x: area.working.right() - margin, y: area.working.y + margin };
        let columns = DEFAULT_COLUMNS.iter().map(|c| c.iter().copied().filter(has).collect::<Vec<_>>());
        groups.push(Group {
            area,
            space: Rect::at(corner, Size::new(0, 0)),
            from_right: true,
            from_bottom: false,
            columns: columns.filter(|c| !c.is_empty()).collect(),
        });
    } else {
        // Widgets that the arrangement does not have join the biggest group.
        let known: Vec<Slot> = groups.iter().flat_map(|g| g.columns.iter().flatten().copied()).collect();
        let count = |g: &Group| g.columns.iter().map(Vec::len).sum::<usize>();
        let biggest = groups.iter_mut().min_by_key(|g| Reverse(count(g))).expect("a group");
        for &slot in Slot::ALL.iter().filter(|slot| has(slot) && !known.contains(slot)) {
            let columns = &mut biggest.columns;
            if columns.len() > 1 && columns.iter().all(|c| c.len() == 1) {
                columns.insert(if biggest.from_right { 0 } else { columns.len() }, vec![slot]);
            } else {
                columns.iter_mut().min_by_key(|c| c.len()).expect("a column").push(slot);
            }
        }
    }

    let place = |group: Group| {
        let area = group.area;
        line_up_group(group, items).into_iter().map(move |(slot, rect)| (slot, area, rect))
    };
    groups.into_iter().flat_map(place).collect()
}

fn find_groups(arrangement: &[(Slot, Rect)], areas: &[Area]) -> Vec<Group> {
    let mut by_area: Vec<(Area, Vec<(Slot, Rect)>)> = Vec::new();
    for &(slot, rect) in arrangement {
        let area = nearest_area(rect.location(), areas);
        match by_area.iter_mut().find(|(known, _)| *known == area) {
            Some((_, members)) => members.push((slot, rect)),
            None => by_area.push((area, vec![(slot, rect)])),
        }
    }

    let mut groups = Vec::new();
    for (area, mut left) in by_area {
        let reach = scaled(GROUP_DISTANCE, area.scale);
        left.sort_by_key(|(slot, _)| *slot);
        while !left.is_empty() {
            let mut members = vec![left.remove(0)];
            let mut next = 0;
            while let Some((_, rect)) = members.get(next) {
                let near = rect.inflated(reach);
                members.extend(left.extract_if(.., |(_, other)| near.intersects(other)));
                next += 1;
            }

            let space = members.iter().map(|(_, rect)| *rect).reduce(Rect::union).expect("a member");
            let working = area.working;
            let (above, below) = (space.y - working.y, working.bottom() - space.bottom());
            groups.push(Group {
                area,
                space,
                from_right: working.right() - space.right() < space.x - working.x,
                // A column that nearly fills the screen still starts at the top.
                from_bottom: below < above && above > working.height / 6,
                columns: find_columns(members),
            });
        }
    }
    groups
}

fn find_columns(mut members: Vec<(Slot, Rect)>) -> Vec<Vec<Slot>> {
    members.sort_by_key(|(_, rect)| (rect.x + rect.width / 2, rect.y));
    let mut columns: Vec<Vec<(Slot, Rect)>> = Vec::new();
    for member in members {
        let rect = member.1;
        // Widgets that share half of their width stand below each other.
        let is_below = |column: &&mut Vec<(Slot, Rect)>| {
            let first = column[0].1;
            let shared = first.right().min(rect.right()) - first.x.max(rect.x);
            shared * 2 >= first.width.min(rect.width)
        };
        match columns.last_mut().filter(is_below) {
            Some(column) => column.push(member),
            None => columns.push(vec![member]),
        }
    }
    let slots = |mut column: Vec<(Slot, Rect)>| {
        column.sort_by_key(|(_, rect)| rect.y);
        column.into_iter().map(|(slot, _)| slot).collect()
    };
    columns.into_iter().map(slots).collect()
}

fn line_up_group(group: Group, items: &[Item]) -> Vec<(Slot, Rect)> {
    let Group { area, space, from_right, from_bottom, mut columns } = group;
    let gap = scaled(GAP, area.scale);
    let max_height = area.working.height - 2 * scaled(MARGIN, area.scale);
    let size =
        |slot: Slot| items.iter().find(|i| i.slot == slot).expect("only shown widgets").base_size.scaled(area.scale);
    let mut result: Vec<(Slot, Rect)> = Vec::new();

    // Outwards from the edge that the group keeps to. A column that got too tall goes on in a new
    // one next to it.
    if from_right {
        columns.reverse();
    }
    let mut x = if from_right { space.right() } else { space.x };
    for column in columns {
        let mut parts: Vec<(i32, Vec<(Slot, Size)>)> = Vec::new();
        for slot in column {
            let size = size(slot);
            match parts.last_mut() {
                Some((height, part)) if *height + gap + size.height <= max_height => {
                    *height += gap + size.height;
                    part.push((slot, size));
                }
                _ => parts.push((size.height, vec![(slot, size)])),
            }
        }
        for (height, part) in parts {
            let width = part.iter().map(|(_, size)| size.width).max().unwrap_or(0);
            let mut y = if from_bottom { space.bottom() - height } else { space.y };
            for (slot, size) in part {
                let x = if from_right { x - size.width } else { x };
                result.push((slot, Rect::at(Point { x, y }, size)));
                y += size.height + gap;
            }
            x += if from_right { -(width + gap) } else { width + gap };
        }
    }

    // The group moves as a whole when it would leave the screen.
    let all = result.iter().map(|(_, rect)| *rect).reduce(Rect::union).unwrap_or_default();
    let inside = all.clamped(&area.working);
    for (_, rect) in &mut result {
        rect.x += inside.x - all.x;
        rect.y += inside.y - all.y;
    }
    result
}

fn find_spot(home: &Home, homes: &[Home], placed: &[Rect], areas: &[Area]) -> Rect {
    if !placed.iter().any(|p| home.rect.intersects(p)) {
        return home.rect;
    }
    let is_column = is_column(home, homes, placed);
    let mut nearest: Vec<&Area> = areas.iter().collect();
    nearest.sort_by_key(|a| (**a != home.area, distance_squared(home.rect.location(), &a.bounds)));
    let spot = |area: &Area| {
        let size = home.item.base_size.scaled(area.scale);
        let start = Rect::at(home.rect.location(), size).clamped(&area.working);
        let gap = scaled(GAP, area.scale);
        nearest_free(start, &area.working, placed, gap, is_column)
            .or_else(|| nearest_free(start, &area.working, placed, 0, is_column))
    };
    // Every monitor can be full.
    nearest.into_iter().find_map(spot).unwrap_or(home.rect)
}

fn is_column(home: &Home, homes: &[Home], placed: &[Rect]) -> bool {
    let others = homes.iter().filter(|h| h.item.slot != home.item.slot).map(|h| &h.rect).chain(placed);
    let (mut dx, mut dy) = (0, 0);
    for other in others.filter(|other| home.rect.intersects(other)) {
        dx += i64::from((other.x - home.rect.x).abs());
        dy += i64::from((other.y - home.rect.y).abs());
    }
    dy >= dx
}

/// The closest free spot always has each edge either where it started or against a neighbour or the
/// edge of the screen, so only those are tried.
fn nearest_free(start: Rect, area: &Rect, placed: &[Rect], gap: i32, is_column: bool) -> Option<Rect> {
    if start.width > area.width || start.height > area.height {
        return None;
    }
    let mut xs = vec![start.x, area.x, area.right() - start.width];
    let mut ys = vec![start.y, area.y, area.bottom() - start.height];
    for p in placed {
        xs.extend([p.x - gap - start.width, p.right() + gap]);
        ys.extend([p.y - gap - start.height, p.bottom() + gap]);
    }
    let blocked: Vec<Rect> = placed.iter().map(|p| p.inflated(gap)).collect();

    let (x_cost, y_cost) = if is_column { (CROSS_AXIS_COST, 1.0) } else { (1.0, CROSS_AXIS_COST) };
    let mut best: Option<(f64, Rect)> = None;
    for &x in &xs {
        for &y in &ys {
            let candidate = Rect { x, y, ..start };
            if !area.contains(&candidate) || blocked.iter().any(|b| candidate.intersects(b)) {
                continue;
            }
            let (dx, dy) = (f64::from(x - start.x) * x_cost, f64::from(y - start.y) * y_cost);
            let cost = dx * dx + dy * dy;
            if best.is_none_or(|(lowest, _)| cost < lowest) {
                best = Some((cost, candidate));
            }
        }
    }
    best.map(|(_, rect)| rect)
}

/// A widget that is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    pub slot: Slot,
    /// In the current style and widget scale, at 96 DPI.
    pub base_size: Size,
    /// Where the window is. The manager changes it, and the window has to follow.
    pub bounds: Rect,
}

/// Keeps the widgets from covering each other. The spots that the user chose stay in the settings; a
/// widget that has to make room is only moved on screen, so it returns when there is room again.
/// Every style has its own spots.
#[derive(Default)]
pub struct LayoutManager {
    /// What the last arrangement was based on.
    arranged: Vec<(Slot, Size, Option<Point>)>,
    areas: Vec<Area>,
}

impl LayoutManager {
    /// For everything that may change the widgets, but not while one is dragged. Widgets that the
    /// user placed stay unless the style, a size or a position changed; the others are lined up
    /// again, so that hiding or showing one leaves no gap. `force` arranges all of them.
    ///
    /// Says whether the settings have to be saved.
    #[must_use]
    pub fn update(&mut self, widgets: &mut [Shown], settings: &mut Settings, areas: &[Area], force: bool) -> bool {
        let has_changed = |w: &Shown| self.find(w.slot).is_some_and(|last| *last != describe(w, settings));
        let all = force || areas != self.areas || widgets.iter().any(has_changed);

        self.place(widgets, settings, areas, all);
        // Older versions saved only the position. Without the sizes, widgets that have no spot could
        // not be lined up right.
        let mut is_added = false;
        for w in widgets.iter() {
            if let Some(saved) = settings.spot(w.slot)
                && saved.size() == Size::new(0, 0)
            {
                settings.set_spot(w.slot, Some(Rect::at(saved.location(), w.bounds.size())));
                is_added = true;
            }
        }
        if is_added && widgets.iter().any(|w| settings.spot(w.slot).is_none()) {
            self.place(widgets, settings, areas, all);
        }
        self.remember(widgets, settings, areas);
        is_added
    }

    /// The user dropped a widget, whose `bounds` say where. When it landed on another one it slides
    /// to the nearest free spot. The others stay where they are, and the whole arrangement is kept
    /// for this style. The settings have to be saved afterwards.
    pub fn dropped(&mut self, slot: Slot, widgets: &mut [Shown], settings: &mut Settings, areas: &[Area]) {
        if let Some(w) = widgets.iter().find(|w| w.slot == slot) {
            settings.set_spot(slot, Some(w.bounds));
        }
        let items: Vec<Item> = widgets
            .iter()
            .map(|w| Item {
                slot: w.slot,
                base_size: w.base_size,
                saved: settings.spot(w.slot).map(|s| s.location()),
                pinned: (w.slot != slot).then_some(w.bounds),
            })
            .collect();
        let spots = arrange(&items, areas, &settings.arranged_spots());
        if let Some(&(_, spot)) = spots.iter().find(|(s, _)| *s == slot) {
            settings.set_spot(slot, Some(spot));
            for w in widgets.iter_mut() {
                if w.slot == slot {
                    w.bounds = spot;
                    continue;
                }
                // A widget that had made room can now have its own spot taken by the dropped one.
                // Then its current place becomes its spot, as for one that was placed automatically.
                let is_free = |saved: Rect| !Rect::at(saved.location(), w.bounds.size()).intersects(&spot);
                if !settings.spot(w.slot).is_some_and(is_free) {
                    settings.set_spot(w.slot, Some(w.bounds));
                }
            }
        }
        self.remember(widgets, settings, areas);
    }

    fn place(&self, widgets: &mut [Shown], settings: &Settings, areas: &[Area], all: bool) {
        let item = |w: &Shown| {
            let saved = settings.spot(w.slot).map(|s| s.location());
            let stays = !all && saved.is_some() && self.find(w.slot).is_some();
            Item { slot: w.slot, base_size: w.base_size, saved, pinned: stays.then_some(w.bounds) }
        };
        let items: Vec<Item> = widgets.iter().map(item).collect();
        for (slot, spot) in arrange(&items, areas, &settings.arranged_spots()) {
            if let Some(w) = widgets.iter_mut().find(|w| w.slot == slot) {
                w.bounds = spot;
            }
        }
    }

    fn find(&self, slot: Slot) -> Option<&(Slot, Size, Option<Point>)> {
        self.arranged.iter().find(|(s, ..)| *s == slot)
    }

    fn remember(&mut self, widgets: &[Shown], settings: &Settings, areas: &[Area]) {
        self.arranged = widgets.iter().map(|w| describe(w, settings)).collect();
        self.areas = areas.to_vec();
    }
}

fn describe(w: &Shown, settings: &Settings) -> (Slot, Size, Option<Point>) {
    (w.slot, w.base_size, settings.spot(w.slot).map(|s| s.location()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::Style;

    const fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
        Rect { x, y, width, height }
    }

    const ULTRAWIDE: Area = Area { bounds: rect(0, 0, 3440, 1440), working: rect(0, 0, 3440, 1392), scale: 1.0 };
    const LARGE_ON_THE_LEFT: Area =
        Area { bounds: rect(-3840, 0, 3840, 2160), working: rect(-3840, 0, 3840, 2088), scale: 1.5 };
    const TWO: [Area; 2] = [ULTRAWIDE, LARGE_ON_THE_LEFT];

    /// A real layout: a tight column made in the Minimal style.
    const MINIMAL_COLUMN: [(Slot, i32, i32); 6] = [
        (Slot::Gpu, 2231, 242),
        (Slot::Cost, 2257, 353),
        (Slot::Network, 2285, 479),
        (Slot::Cpu, 2295, 571),
        (Slot::Ram, 2274, 689),
        (Slot::Disk, 2262, 790),
    ];

    fn items(style: Style, percent: i32, saved: impl Fn(Slot) -> Option<Point>) -> Vec<Item> {
        let item = |&slot: &Slot| Item {
            slot,
            base_size: style.base_size(slot).scaled(percent as f32 / 100.0),
            saved: saved(slot),
            pinned: None,
        };
        Slot::ALL.iter().map(item).collect()
    }

    fn item(slot: Slot, (width, height): (i32, i32), (x, y): (i32, i32)) -> Item {
        Item { slot, base_size: Size::new(width, height), saved: Some(Point { x, y }), pinned: None }
    }

    fn in_minimal_column(slot: Slot) -> Option<Point> {
        MINIMAL_COLUMN.iter().find(|(s, ..)| *s == slot).map(|&(_, x, y)| Point { x, y })
    }

    fn of(spots: &[(Slot, Rect)], slot: Slot) -> Rect {
        spots.iter().find(|(s, _)| *s == slot).expect("a spot").1
    }

    #[track_caller]
    fn assert_tidy(spots: &[(Slot, Rect)], areas: &[Area], context: &str) {
        for (i, (slot, rect)) in spots.iter().enumerate() {
            assert!(areas.iter().any(|a| a.working.contains(rect)), "{context}: {slot:?} {rect:?} is off screen");
            for (other, other_rect) in &spots[..i] {
                assert!(!rect.intersects(other_rect), "{context}: {slot:?} {rect:?} covers {other:?} {other_rect:?}");
            }
        }
    }

    #[test]
    fn every_style_is_tidy_at_every_scale() {
        for percent in 75..=200 {
            for &style in Style::ALL {
                let context = format!("{style:?} {percent}%");
                assert_tidy(&arrange(&items(style, percent, in_minimal_column), &TWO, &[]), &TWO, &context);
                assert_tidy(&arrange(&items(style, percent, |_| None), &TWO, &[]), &TWO, &context);
            }
        }
        let laptop = [Area { bounds: rect(0, 0, 1920, 1080), working: rect(0, 0, 1920, 1032), scale: 1.25 }];
        for &style in Style::ALL {
            let spots = arrange(&items(style, 100, |_| None), &laptop, &[]);
            assert_tidy(&spots, &laptop, "laptop");
            let spots = arrange(&items(style, 100, |_| None), &TWO, &[]);
            assert_eq!(of(&spots, Slot::Ram).y - of(&spots, Slot::Cost).bottom(), GAP);
        }
    }

    #[test]
    fn widgets_that_fit_are_not_moved() {
        let spots = arrange(&items(Style::Minimal, 100, in_minimal_column), &TWO, &[]);
        for (slot, x, y) in MINIMAL_COLUMN {
            assert_eq!(of(&spots, slot).location(), Point { x, y });
        }
    }

    #[test]
    fn only_the_one_in_the_way_moves_along_its_column_or_row() {
        let size = (272, 326);
        let column = [
            item(Slot::Cpu, size, (1000, 100)),
            item(Slot::Gpu, size, (1000, 200)),
            item(Slot::Ram, size, (2000, 100)),
        ];
        let spots = arrange(&column, &TWO, &[]);
        assert_eq!(of(&spots, Slot::Cpu).location(), Point { x: 1000, y: 100 });
        assert_eq!(of(&spots, Slot::Gpu).location(), Point { x: 1000, y: 100 + 326 + GAP });
        assert_eq!(of(&spots, Slot::Ram).location(), Point { x: 2000, y: 100 });

        let row = [item(Slot::Cpu, (408, 92), (500, 50)), item(Slot::Gpu, (408, 92), (700, 50))];
        assert_eq!(of(&arrange(&row, &TWO, &[]), Slot::Gpu).location(), Point { x: 500 + 408 + GAP, y: 50 });
        // The gap follows the scale of the monitor.
        let large = [item(Slot::Cpu, (200, 100), (-3000, 100)), item(Slot::Gpu, (200, 100), (-3000, 150))];
        assert_eq!(of(&arrange(&large, &TWO, &[]), Slot::Gpu), rect(-3000, 100 + 150 + 21, 300, 150));
    }

    #[test]
    fn a_full_monitor_spills_over() {
        let area = |bounds| Area { bounds, working: bounds, scale: 1.0 };
        let areas = [area(rect(0, 0, 500, 400)), area(rect(500, 0, 800, 600))];
        let both = [item(Slot::Cpu, (400, 300), (0, 0)), item(Slot::Gpu, (400, 300), (20, 20))];
        let spots = arrange(&both, &areas, &[]);
        assert!(areas[0].working.contains(&of(&spots, Slot::Cpu)) && areas[1].working.contains(&of(&spots, Slot::Gpu)));

        let tiny = [area(rect(0, 0, 300, 340))];
        let spots = arrange(&items(Style::Bento, 100, |_| None), &tiny, &[]);
        assert!(spots.len() == 6 && spots.iter().all(|(_, r)| tiny[0].working.contains(r)));
    }

    #[test]
    fn groups_keep_to_their_corners() {
        let arrangement = [
            (Slot::Cpu, rect(20, 20, 272, 326)),
            (Slot::Gpu, rect(20, 360, 272, 326)),
            (Slot::Ram, rect(3150, 1140, 276, 236)),
            (Slot::Disk, rect(-3800, 30, 414, 354)),
        ];
        let mut items = items(Style::Minimal, 100, |_| None);
        items.retain(|i| arrangement.iter().any(|(slot, _)| *slot == i.slot));
        let spots = arrange(&items, &TWO, &arrangement);
        assert_eq!(of(&spots, Slot::Cpu), rect(20, 20, 194, 74));
        assert_eq!(of(&spots, Slot::Gpu), rect(20, 20 + 74 + GAP, 194, 74));
        assert_eq!((of(&spots, Slot::Ram).right(), of(&spots, Slot::Ram).bottom()), (3426, 1376));
        assert_eq!(of(&spots, Slot::Disk), rect(-3800, 30, 291, 111));
    }

    /// The windows, their settings and the manager together.
    struct Desk {
        settings: Settings,
        manager: LayoutManager,
        widgets: Vec<Shown>,
    }

    impl Desk {
        fn new(style: Style, slots: &[Slot]) -> Self {
            let settings = Settings { widget_style: style.name().into(), ..Settings::default() };
            let shown = |&slot: &Slot| Shown { slot, base_size: style.base_size(slot), bounds: Rect::default() };
            Self { settings, manager: LayoutManager::default(), widgets: slots.iter().map(shown).collect() }
        }

        fn put(&mut self, slot: Slot, x: i32, y: i32) {
            let size = self.settings.style().base_size(slot);
            self.settings.set_spot(slot, Some(Rect::at(Point { x, y }, size)));
        }

        fn update(&mut self) -> bool {
            let style = self.settings.style();
            self.widgets.iter_mut().for_each(|w| w.base_size = style.base_size(w.slot));
            self.manager.update(&mut self.widgets, &mut self.settings, &TWO, false)
        }

        fn show(&mut self, style: Style) -> Vec<Rect> {
            self.settings.widget_style = style.name().into();
            self.update();
            self.widgets.iter().map(|w| w.bounds).collect()
        }

        fn drag(&mut self, slot: Slot, x: i32, y: i32) {
            let widget = self.widgets.iter_mut().find(|w| w.slot == slot).expect("it is shown");
            widget.bounds = Rect::at(Point { x, y }, widget.base_size);
            self.manager.dropped(slot, &mut self.widgets, &mut self.settings, &TWO);
        }

        fn bounds(&self, slot: Slot) -> Rect {
            self.widgets.iter().find(|w| w.slot == slot).expect("it is shown").bounds
        }
    }

    #[test]
    fn a_new_widget_goes_around_the_others() {
        let mut desk = Desk::new(Style::Minimal, &[Slot::Cpu]);
        desk.put(Slot::Cpu, 1000, 100);
        desk.put(Slot::Gpu, 1000, 90); // Sorts first, but arrives second.
        desk.update();
        desk.widgets.push(Shown { slot: Slot::Gpu, ..desk.widgets[0] });
        desk.update();
        let gpu = desk.bounds(Slot::Gpu);
        assert_eq!(desk.bounds(Slot::Cpu).location(), Point { x: 1000, y: 100 });
        assert!(!gpu.intersects(&desk.bounds(Slot::Cpu)));

        // Hiding one moves no other that the user placed.
        desk.widgets.remove(0);
        desk.update();
        assert_eq!(desk.bounds(Slot::Gpu), gpu);
    }

    #[test]
    fn a_dropped_widget_slides_aside_and_is_saved() {
        let mut desk = Desk::new(Style::Minimal, &[Slot::Cpu, Slot::Gpu]);
        desk.put(Slot::Cpu, 1000, 100);
        desk.put(Slot::Gpu, 1500, 100);
        desk.update();
        desk.drag(Slot::Gpu, 1010, 130);
        let (cpu, gpu) = (desk.bounds(Slot::Cpu), desk.bounds(Slot::Gpu));
        assert!(cpu.location() == Point { x: 1000, y: 100 } && !cpu.intersects(&gpu));
        assert_eq!(desk.settings.spot(Slot::Gpu), Some(gpu));
    }

    #[test]
    fn every_style_keeps_its_own_spots() {
        let mut desk = Desk::new(Style::Bento, &[Slot::Cpu, Slot::Gpu]);
        desk.update();
        desk.drag(Slot::Cpu, 100, 50);
        desk.drag(Slot::Gpu, 104, 380);
        let bento = desk.show(Style::Bento);

        // No spots here yet: lined up at the same corner.
        let minimal = desk.show(Style::Minimal);
        assert_eq!(minimal[0].location(), Point { x: 100, y: 50 });
        assert_eq!(minimal[1].location(), Point { x: 100, y: 50 + 74 + GAP });
        assert_eq!(desk.settings.spot(Slot::Cpu), None);

        desk.drag(Slot::Gpu, 900, 600);
        let minimal = desk.show(Style::Minimal);
        assert_eq!([minimal[0].location(), minimal[1].location()], [Point { x: 100, y: 50 }, Point { x: 900, y: 600 }]);
        assert_eq!(desk.show(Style::Bento), bento);
        assert_eq!(desk.show(Style::Minimal), minimal);

        // A reset puts only the current style back to the default places.
        desk.settings.reset_spots();
        assert_eq!(desk.show(Style::Minimal)[0].right(), ULTRAWIDE.working.right() - 20);
        assert_eq!(desk.show(Style::Bento), bento);
    }

    #[test]
    fn automatic_widgets_close_the_gap() {
        let mut desk = Desk::new(Style::Minimal, &[Slot::Cost, Slot::Ram]);
        desk.update();
        assert_eq!(desk.bounds(Slot::Ram).y, 20 + 74 + GAP);
        desk.widgets.remove(0);
        desk.update();
        assert_eq!(desk.bounds(Slot::Ram).y, 20);
    }

    #[test]
    fn positions_of_an_older_version_get_their_size() {
        let mut desk = Desk::new(Style::Minimal, &[Slot::Cpu]);
        desk.settings.set_spot(Slot::Cpu, Some(rect(1000, 100, 0, 0)));
        assert!(desk.update() && !desk.update());
        assert_eq!(desk.bounds(Slot::Cpu), rect(1000, 100, 194, 74));
        assert_eq!(desk.settings.spot(Slot::Cpu), Some(desk.bounds(Slot::Cpu)));
    }
}

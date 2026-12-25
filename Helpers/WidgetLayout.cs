using System;
using System.Collections.Generic;
using System.Drawing;
using System.Linq;

namespace HotCPU.Helpers
{
    internal enum WidgetSlot { Cpu, Gpu, Cost, Ram, Network, Disk }

    /// <summary>One monitor: where it is, the part widgets may use, and its scale (1 = 96 DPI).</summary>
    internal readonly record struct WidgetArea(Rectangle Bounds, Rectangle Working, float Scale);

    /// <summary>
    /// A widget to place. <paramref name="Saved"/> is the spot the user dragged
    /// it to, or null to line it up automatically. <paramref name="Pinned"/>
    /// widgets keep exactly these bounds and the others go around them.
    /// </summary>
    internal sealed record WidgetLayoutItem(
        WidgetSlot Slot, Size BaseSize, Point? Saved, Rectangle? Pinned = null);

    /// <summary>
    /// Works out where the desktop widgets go so that none covers another.
    /// Pure geometry: no windows and no settings.
    /// </summary>
    internal static class WidgetLayout
    {
        /// <summary>Space left around a widget that had to move, at 96 DPI.</summary>
        internal const int Gap = 14;
        private const int Margin = 20;

        /// <summary>Widgets no further apart than this are lined up together, at 96 DPI.</summary>
        internal const int GroupDistance = 64;

        // Without an arrangement by the user: from the top right corner of the
        // primary monitor. Left to right.
        private static readonly WidgetSlot[][] DefaultColumns =
        {
            new[] { WidgetSlot.Disk },
            new[] { WidgetSlot.Cost, WidgetSlot.Ram, WidgetSlot.Network },
            new[] { WidgetSlot.Cpu, WidgetSlot.Gpu },
        };

        // Moving across the line the widgets stand in costs more than moving
        // along it, so a column stays a column and a row stays a row.
        private const double CrossAxisCost = 3;

        internal static Size Scale(Size baseSize, float scale) => new(
            (int)Math.Round(baseSize.Width * scale),
            (int)Math.Round(baseSize.Height * scale));

        internal static Rectangle Clamp(Rectangle r, Rectangle area) => new(
            Math.Clamp(r.X, area.Left, Math.Max(area.Left, area.Right - r.Width)),
            Math.Clamp(r.Y, area.Top, Math.Max(area.Top, area.Bottom - r.Height)),
            r.Width, r.Height);

        /// <param name="areas">All monitors, the primary one first.</param>
        /// <param name="arrangement">
        /// The user's latest arrangement, possibly made in another style. Widgets
        /// without a spot of their own keep its groups, columns and order.
        /// </param>
        internal static Dictionary<WidgetSlot, Rectangle> Arrange(
            IReadOnlyCollection<WidgetLayoutItem> items, IReadOnlyList<WidgetArea> areas,
            IReadOnlyDictionary<WidgetSlot, Rectangle>? arrangement = null)
        {
            var result = new Dictionary<WidgetSlot, Rectangle>();
            if (areas.Count == 0) return result;

            var placed = new List<Rectangle>();
            foreach (var item in items)
            {
                if (item.Pinned is not Rectangle pinned) continue;
                result[item.Slot] = pinned;
                placed.Add(pinned);
            }

            var linedUp = items.Any(i => i.Pinned is null && i.Saved is null)
                ? LineUp(items, areas, arrangement)
                : new();
            var homes = items.Where(i => i.Pinned is null).Select(i => GetHome(i, areas, linedUp)).ToList();

            // Spots the user chose come before automatic ones. Within each group,
            // widgets that are in nobody's way keep their spot; the rest are
            // fitted around them from the top down.
            foreach (var group in homes.GroupBy(h => h.Item.Saved is null).OrderBy(g => g.Key))
            {
                var ordered = group
                    .OrderBy(h => group.Any(o => o != h && o.Rect.IntersectsWith(h.Rect)))
                    .ThenBy(h => h.Rect.Y).ThenBy(h => h.Rect.X).ThenBy(h => h.Item.Slot);
                foreach (var home in ordered)
                {
                    var rect = FindSpot(home, homes, placed, areas);
                    result[home.Item.Slot] = rect;
                    placed.Add(rect);
                }
            }
            return result;
        }

        private sealed record Home(WidgetLayoutItem Item, WidgetArea Area, Rectangle Rect);

        private static Home GetHome(
            WidgetLayoutItem item, IReadOnlyList<WidgetArea> areas, Dictionary<WidgetSlot, (WidgetArea Area, Rectangle Rect)> linedUp)
        {
            if (item.Saved is not Point saved)
            {
                var (home, rect) = linedUp[item.Slot];
                return new Home(item, home, Clamp(rect, home.Working));
            }
            var area = NearestArea(saved, areas);
            return new Home(item, area, Clamp(new Rectangle(saved, Scale(item.BaseSize, area.Scale)), area.Working));
        }

        private static WidgetArea NearestArea(Point point, IReadOnlyList<WidgetArea> areas) =>
            areas.OrderBy(a => DistanceSquared(point, a.Bounds)).First();

        /// <summary>
        /// Widgets that stand together: their columns from left to right, and the
        /// screen edges they keep to. <paramref name="Box"/> is the space they took up.
        /// </summary>
        private sealed record Group(
            WidgetArea Area, Rectangle Box, bool FromRight, bool FromBottom, List<List<WidgetSlot>> Columns);

        /// <summary>
        /// Lines the widgets up in columns with equal gaps. Groups may still
        /// cover each other when they grow; <see cref="FindSpot"/> sorts that out.
        /// </summary>
        private static Dictionary<WidgetSlot, (WidgetArea Area, Rectangle Rect)> LineUp(
            IReadOnlyCollection<WidgetLayoutItem> items, IReadOnlyList<WidgetArea> areas,
            IReadOnlyDictionary<WidgetSlot, Rectangle>? arrangement)
        {
            var sizes = items.ToDictionary(i => i.Slot, i => i.BaseSize);
            var groups = FindGroups(arrangement, areas);
            foreach (var group in groups)
            {
                foreach (var column in group.Columns) column.RemoveAll(s => !sizes.ContainsKey(s));
                group.Columns.RemoveAll(c => c.Count == 0);
            }
            groups.RemoveAll(g => g.Columns.Count == 0);

            if (groups.Count == 0)
            {
                var area = areas[0];
                int margin = (int)Math.Round(Margin * area.Scale);
                var corner = new Rectangle(area.Working.Right - margin, area.Working.Top + margin, 0, 0);
                groups.Add(new Group(area, corner, FromRight: true, FromBottom: false, DefaultColumns
                    .Select(c => c.Where(sizes.ContainsKey).ToList()).Where(c => c.Count > 0).ToList()));
            }
            else
            {
                // Widgets the arrangement does not have join the biggest group.
                var biggest = groups.OrderByDescending(g => g.Columns.Sum(c => c.Count)).First();
                foreach (var slot in sizes.Keys.Except(groups.SelectMany(g => g.Columns).SelectMany(c => c)).OrderBy(s => s).ToList())
                {
                    bool isRow = biggest.Columns.Count > 1 && biggest.Columns.All(c => c.Count == 1);
                    if (isRow) biggest.Columns.Insert(biggest.FromRight ? 0 : biggest.Columns.Count, new() { slot });
                    else biggest.Columns.OrderBy(c => c.Count).First().Add(slot);
                }
            }

            var result = new Dictionary<WidgetSlot, (WidgetArea, Rectangle)>();
            foreach (var group in groups)
                foreach (var (slot, rect) in LineUp(group, sizes))
                    result[slot] = (group.Area, rect);
            return result;
        }

        private static List<Group> FindGroups(IReadOnlyDictionary<WidgetSlot, Rectangle>? arrangement, IReadOnlyList<WidgetArea> areas)
        {
            var groups = new List<Group>();
            if (arrangement is null) return groups;

            foreach (var onArea in arrangement.GroupBy(a => NearestArea(a.Value.Location, areas)))
            {
                var area = onArea.Key;
                int reach = (int)Math.Round(GroupDistance * area.Scale);
                var left = onArea.OrderBy(a => a.Key).ToList();
                while (left.Count > 0)
                {
                    var members = new List<KeyValuePair<WidgetSlot, Rectangle>> { left[0] };
                    left.RemoveAt(0);
                    for (int i = 0; i < members.Count; i++)
                    {
                        var near = Rectangle.Inflate(members[i].Value, reach, reach);
                        members.AddRange(left.Where(o => near.IntersectsWith(o.Value)));
                        left.RemoveAll(o => near.IntersectsWith(o.Value));
                    }

                    var box = members.Select(m => m.Value).Aggregate(Rectangle.Union);
                    var working = area.Working;
                    int above = box.Top - working.Top, below = working.Bottom - box.Bottom;
                    groups.Add(new Group(area, box,
                        FromRight: working.Right - box.Right < box.Left - working.Left,
                        // A column that nearly fills the screen still starts at the top.
                        FromBottom: below < above && above > working.Height / 6,
                        FindColumns(members)));
                }
            }
            return groups;
        }

        private static List<List<WidgetSlot>> FindColumns(List<KeyValuePair<WidgetSlot, Rectangle>> members)
        {
            var columns = new List<List<KeyValuePair<WidgetSlot, Rectangle>>>();
            foreach (var member in members.OrderBy(m => m.Value.Left + m.Value.Width / 2).ThenBy(m => m.Value.Top))
            {
                var rect = member.Value;
                var column = columns.LastOrDefault();
                var first = column?[0].Value ?? default;
                int shared = Math.Min(first.Right, rect.Right) - Math.Max(first.Left, rect.Left);
                if (column is null || shared * 2 < Math.Min(first.Width, rect.Width))
                    columns.Add(column = new());
                column.Add(member);
            }
            return columns.Select(c => c.OrderBy(m => m.Value.Top).Select(m => m.Key).ToList()).ToList();
        }

        private static Dictionary<WidgetSlot, Rectangle> LineUp(Group group, Dictionary<WidgetSlot, Size> baseSizes)
        {
            var (area, box, fromRight, fromBottom, columns) = group;
            int gap = (int)Math.Round(Gap * area.Scale);
            int maxHeight = area.Working.Height - 2 * (int)Math.Round(Margin * area.Scale);
            var result = new Dictionary<WidgetSlot, Rectangle>();

            // Outwards from the edge the group keeps to. A column that got too
            // tall goes on in a new one next to it.
            int x = fromRight ? box.Right : box.Left;
            foreach (var column in fromRight ? columns.AsEnumerable().Reverse() : columns)
            {
                var rest = new Queue<(WidgetSlot Slot, Size Size)>(column.Select(s => (s, Scale(baseSizes[s], area.Scale))));
                while (rest.Count > 0)
                {
                    var part = new List<(WidgetSlot Slot, Size Size)> { rest.Dequeue() };
                    int height = part[0].Size.Height;
                    while (rest.Count > 0 && height + gap + rest.Peek().Size.Height <= maxHeight)
                    {
                        height += gap + rest.Peek().Size.Height;
                        part.Add(rest.Dequeue());
                    }

                    int width = part.Max(p => p.Size.Width);
                    int y = fromBottom ? box.Bottom - height : box.Top;
                    foreach (var (slot, size) in part)
                    {
                        result[slot] = new Rectangle(new Point(fromRight ? x - size.Width : x, y), size);
                        y += size.Height + gap;
                    }
                    x += fromRight ? -(width + gap) : width + gap;
                }
            }

            // Move the group as a whole when it would leave the screen.
            var all = result.Values.Aggregate(Rectangle.Union);
            var inside = Clamp(all, area.Working);
            foreach (var slot in result.Keys.ToList())
                result[slot] = result[slot] with { X = result[slot].X + inside.X - all.X, Y = result[slot].Y + inside.Y - all.Y };
            return result;
        }

        private static Rectangle FindSpot(Home home, List<Home> homes, List<Rectangle> placed, IReadOnlyList<WidgetArea> areas)
        {
            if (!placed.Any(home.Rect.IntersectsWith)) return home.Rect;

            bool column = IsColumn(home, homes, placed);
            var nearestFirst = areas
                .OrderBy(a => a != home.Area)
                .ThenBy(a => DistanceSquared(home.Rect.Location, a.Bounds));
            foreach (var area in nearestFirst)
            {
                var start = Clamp(new Rectangle(home.Rect.Location, Scale(home.Item.BaseSize, area.Scale)), area.Working);
                int gap = (int)Math.Round(Gap * area.Scale);
                var spot = NearestFree(start, area.Working, placed, gap, column)
                        ?? NearestFree(start, area.Working, placed, 0, column);
                if (spot is Rectangle found) return found;
            }
            return home.Rect; // Every monitor is full.
        }

        private static bool IsColumn(Home home, List<Home> homes, List<Rectangle> placed)
        {
            long dx = 0, dy = 0;
            var neighbours = homes.Where(h => h != home).Select(h => h.Rect).Concat(placed);
            foreach (var other in neighbours.Where(home.Rect.IntersectsWith))
            {
                dx += Math.Abs(other.X - home.Rect.X);
                dy += Math.Abs(other.Y - home.Rect.Y);
            }
            return dy >= dx;
        }

        /// <summary>
        /// The closest free spot always has each edge either where it started or
        /// against a neighbour or the screen edge, so only those are tried.
        /// </summary>
        private static Rectangle? NearestFree(Rectangle start, Rectangle area, List<Rectangle> placed, int gap, bool column)
        {
            if (start.Width > area.Width || start.Height > area.Height) return null;

            var xs = new HashSet<int> { start.X, area.Left, area.Right - start.Width };
            var ys = new HashSet<int> { start.Y, area.Top, area.Bottom - start.Height };
            var blocked = new List<Rectangle>();
            foreach (var p in placed)
            {
                blocked.Add(Rectangle.Inflate(p, gap, gap));
                xs.Add(p.Left - gap - start.Width);
                xs.Add(p.Right + gap);
                ys.Add(p.Top - gap - start.Height);
                ys.Add(p.Bottom + gap);
            }

            Rectangle? best = null;
            double bestCost = double.MaxValue;
            foreach (int x in xs)
            {
                foreach (int y in ys)
                {
                    var candidate = new Rectangle(x, y, start.Width, start.Height);
                    if (!area.Contains(candidate) || blocked.Any(candidate.IntersectsWith)) continue;
                    double dx = (x - start.X) * (column ? CrossAxisCost : 1);
                    double dy = (y - start.Y) * (column ? 1 : CrossAxisCost);
                    double cost = dx * dx + dy * dy;
                    if (cost >= bestCost) continue;
                    bestCost = cost;
                    best = candidate;
                }
            }
            return best;
        }

        private static long DistanceSquared(Point p, Rectangle r)
        {
            long dx = Math.Max(Math.Max(r.Left - p.X, p.X - (r.Right - 1)), 0);
            long dy = Math.Max(Math.Max(r.Top - p.Y, p.Y - (r.Bottom - 1)), 0);
            return dx * dx + dy * dy;
        }
    }
}

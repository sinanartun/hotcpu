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
    /// it to, or null for the default spot. <paramref name="Pinned"/> widgets
    /// keep exactly these bounds and the others go around them.
    /// <paramref name="WidgetScale"/> is the size chosen in Settings; <paramref name="BaseSize"/>
    /// already includes it.
    /// </summary>
    internal sealed record WidgetLayoutItem(
        WidgetSlot Slot, Size BaseSize, Point? Saved, Rectangle? Pinned = null, float WidgetScale = 1f);

    /// <summary>
    /// Works out where the desktop widgets go so that none covers another.
    /// Pure geometry: no windows and no settings.
    /// </summary>
    internal static class WidgetLayout
    {
        /// <summary>Space left around a widget that had to move, at 96 DPI.</summary>
        internal const int Gap = 14;
        private const int Margin = 20;

        // Moving across the line the widgets stand in costs more than moving
        // along it, so a column stays a column and a row stays a row.
        private const double CrossAxisCost = 3;

        internal static Size Scale(Size baseSize, float scale) => new(
            (int)Math.Round(baseSize.Width * scale),
            (int)Math.Round(baseSize.Height * scale));

        internal static Point DefaultLocation(WidgetSlot slot, Rectangle area, Size size, float scale, float widgetScale = 1f)
        {
            int Px(int v) => (int)Math.Round(v * scale);
            int margin = Px(Margin);
            bool rightColumn = slot is WidgetSlot.Cpu or WidgetSlot.Gpu;
            int x = rightColumn
                ? area.Right - size.Width - margin
                : Math.Max(area.Left + margin, area.Right - (size.Width + margin) * (slot == WidgetSlot.Disk ? 3 : 2));
            int y = area.Top + margin + slot switch
            {
                WidgetSlot.Gpu => size.Height + Px(Gap),
                WidgetSlot.Ram => (int)Math.Round(268 * widgetScale * scale) + Px(Gap),
                WidgetSlot.Network => (int)Math.Round((268 + 236) * widgetScale * scale) + Px(Gap * 2),
                _ => 0,
            };
            return Clamp(new Rectangle(new Point(x, y), size), area).Location;
        }

        internal static Rectangle Clamp(Rectangle r, Rectangle area) => new(
            Math.Clamp(r.X, area.Left, Math.Max(area.Left, area.Right - r.Width)),
            Math.Clamp(r.Y, area.Top, Math.Max(area.Top, area.Bottom - r.Height)),
            r.Width, r.Height);

        /// <param name="areas">All monitors, the primary one first.</param>
        internal static Dictionary<WidgetSlot, Rectangle> Arrange(
            IReadOnlyCollection<WidgetLayoutItem> items, IReadOnlyList<WidgetArea> areas)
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

            var homes = items.Where(i => i.Pinned is null).Select(i => GetHome(i, areas)).ToList();

            // Spots the user chose come before default ones. Within each group,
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

        private static Home GetHome(WidgetLayoutItem item, IReadOnlyList<WidgetArea> areas)
        {
            var area = item.Saved is Point saved
                ? areas.OrderBy(a => DistanceSquared(saved, a.Bounds)).First()
                : areas[0];
            var size = Scale(item.BaseSize, area.Scale);
            var location = item.Saved ?? DefaultLocation(item.Slot, area.Working, size, area.Scale, item.WidgetScale);
            return new Home(item, area, Clamp(new Rectangle(location, size), area.Working));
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

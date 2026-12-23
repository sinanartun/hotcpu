using System;
using System.Collections.Generic;
using System.Drawing;
using System.Linq;
using HotCPU.Helpers;
using Xunit;

namespace HotCPU.Tests
{
    public class WidgetLayoutTests
    {
        private static readonly WidgetArea Ultrawide =
            new(new Rectangle(0, 0, 3440, 1440), new Rectangle(0, 0, 3440, 1392), 1f);
        private static readonly WidgetArea FourKOnTheLeft =
            new(new Rectangle(-3840, 0, 3840, 2160), new Rectangle(-3840, 0, 3840, 2088), 1.5f);
        private static readonly WidgetArea[] TwoMonitors = { Ultrawide, FourKOnTheLeft };

        // A real layout: a tight column made in the Minimal style.
        private static readonly Dictionary<WidgetSlot, Point> MinimalColumn = new()
        {
            [WidgetSlot.Gpu] = new(2231, 242),
            [WidgetSlot.Cost] = new(2257, 353),
            [WidgetSlot.Network] = new(2285, 479),
            [WidgetSlot.Cpu] = new(2295, 571),
            [WidgetSlot.Ram] = new(2274, 689),
            [WidgetSlot.Disk] = new(2262, 790),
        };

        private static Size SizeOf(WidgetSlot slot, DesktopWidgetStyle style) => slot switch
        {
            WidgetSlot.Cost => MetricWidgetStyleRenderer.GetBaseSize(style, new Size(276, 268)),
            WidgetSlot.Ram => MetricWidgetStyleRenderer.GetBaseSize(style, new Size(276, 236)),
            WidgetSlot.Network => MetricWidgetStyleRenderer.GetBaseSize(style, new Size(276, 248)),
            WidgetSlot.Disk => MetricWidgetStyleRenderer.GetBaseSize(style, DiskWidgetForm.BentoSize),
            _ => DesktopWidgetForm.GetBaseSizeForStyle(style),
        };

        private static List<WidgetLayoutItem> Items(DesktopWidgetStyle style, Func<WidgetSlot, Point?> saved) =>
            Enum.GetValues<WidgetSlot>().Select(s => new WidgetLayoutItem(s, SizeOf(s, style), saved(s))).ToList();

        private static void AssertTidy(Dictionary<WidgetSlot, Rectangle> spots, IReadOnlyList<WidgetArea> areas, string context)
        {
            foreach (var (slot, rect) in spots)
            {
                Assert.True(areas.Any(a => a.Working.Contains(rect)), $"{context}: {slot} {rect} is off screen");
                foreach (var (other, otherRect) in spots)
                    Assert.False(slot != other && rect.IntersectsWith(otherRect), $"{context}: {slot} {rect} covers {other} {otherRect}");
            }
        }

        [Fact]
        public void EveryStyle_FromMinimalColumn_NoOverlap()
        {
            foreach (var style in Enum.GetValues<DesktopWidgetStyle>())
                AssertTidy(WidgetLayout.Arrange(Items(style, s => MinimalColumn[s]), TwoMonitors), TwoMonitors, style.ToString());
        }

        [Fact]
        public void EveryStyle_DefaultSpots_NoOverlap()
        {
            var laptop = new[] { new WidgetArea(new Rectangle(0, 0, 1920, 1080), new Rectangle(0, 0, 1920, 1032), 1.25f) };
            foreach (var style in Enum.GetValues<DesktopWidgetStyle>())
            {
                AssertTidy(WidgetLayout.Arrange(Items(style, _ => null), TwoMonitors), TwoMonitors, style.ToString());
                AssertTidy(WidgetLayout.Arrange(Items(style, _ => null), laptop), laptop, "laptop " + style);
            }
        }

        [Fact]
        public void EveryStyle_AtEveryScale_NoOverlap()
        {
            for (int percent = AppSettings.MinWidgetScale; percent <= AppSettings.MaxWidgetScale; percent++)
            foreach (var style in Enum.GetValues<DesktopWidgetStyle>())
            {
                float scale = percent / 100f;
                List<WidgetLayoutItem> Scaled(Func<WidgetSlot, Point?> saved) => Items(style, saved)
                    .Select(i => i with { BaseSize = WidgetLayout.Scale(i.BaseSize, scale), WidgetScale = scale }).ToList();
                AssertTidy(WidgetLayout.Arrange(Scaled(s => MinimalColumn[s]), TwoMonitors), TwoMonitors, $"{style} {percent}%");
                AssertTidy(WidgetLayout.Arrange(Scaled(_ => null), TwoMonitors), TwoMonitors, $"default {style} {percent}%");
            }
        }

        [Fact]
        public void DefaultColumn_KeepsTheSameGapAtEveryScale()
        {
            foreach (float scale in new[] { 0.75f, 1f, 1.25f })
            {
                var items = Items(DesktopWidgetStyle.Bento, _ => null)
                    .Select(i => i with { BaseSize = WidgetLayout.Scale(i.BaseSize, scale), WidgetScale = scale });
                var spots = WidgetLayout.Arrange(items.ToList(), new[] { Ultrawide });
                Assert.Equal(WidgetLayout.Gap, spots[WidgetSlot.Ram].Top - spots[WidgetSlot.Cost].Bottom);
                Assert.Equal(WidgetLayout.Gap, spots[WidgetSlot.Network].Top - spots[WidgetSlot.Ram].Bottom);
            }
        }

        [Fact]
        public void RandomSpots_NoOverlap_AndFreeWidgetsStay()
        {
            var random = new Random(12345);
            var styles = Enum.GetValues<DesktopWidgetStyle>();
            for (int i = 0; i < 3000; i++)
            {
                var style = styles[random.Next(styles.Length)];
                // Half of the rounds put everything close together.
                int spread = i % 2 == 0 ? 400 : 5000;
                var origin = new Point(random.Next(-3840, 3300), random.Next(0, 1400));
                var items = Items(style, _ => random.Next(5) == 0
                    ? null
                    : new Point(origin.X + random.Next(spread) - spread / 2, origin.Y + random.Next(spread) - spread / 2));

                var spots = WidgetLayout.Arrange(items, TwoMonitors);
                Assert.Equal(6, spots.Count);
                AssertTidy(spots, TwoMonitors, $"round {i} {style}");
            }
        }

        [Fact]
        public void WidgetsThatFit_AreNotMoved()
        {
            var spots = WidgetLayout.Arrange(Items(DesktopWidgetStyle.Minimal, s => MinimalColumn[s]), TwoMonitors);
            foreach (var (slot, point) in MinimalColumn)
                Assert.Equal(point, spots[slot].Location);
        }

        [Fact]
        public void OnlyTheCollidingWidgetMoves_AndAColumnStaysAColumn()
        {
            var size = new Size(272, 326);
            var spots = WidgetLayout.Arrange(new[]
            {
                new WidgetLayoutItem(WidgetSlot.Cpu, size, new Point(1000, 100)),
                new WidgetLayoutItem(WidgetSlot.Gpu, size, new Point(1000, 200)),
                new WidgetLayoutItem(WidgetSlot.Ram, size, new Point(2000, 100)),
            }, TwoMonitors);

            Assert.Equal(new Point(1000, 100), spots[WidgetSlot.Cpu].Location);
            Assert.Equal(new Point(1000, 100 + 326 + WidgetLayout.Gap), spots[WidgetSlot.Gpu].Location);
            Assert.Equal(new Point(2000, 100), spots[WidgetSlot.Ram].Location);
        }

        [Fact]
        public void ARowStaysARow()
        {
            var size = new Size(408, 92);
            var spots = WidgetLayout.Arrange(new[]
            {
                new WidgetLayoutItem(WidgetSlot.Cpu, size, new Point(500, 50)),
                new WidgetLayoutItem(WidgetSlot.Gpu, size, new Point(700, 50)),
            }, TwoMonitors);

            Assert.Equal(new Point(500, 50), spots[WidgetSlot.Cpu].Location);
            Assert.Equal(new Point(500 + 408 + WidgetLayout.Gap, 50), spots[WidgetSlot.Gpu].Location);
        }

        [Fact]
        public void SizesAndGapFollowTheMonitorScale()
        {
            var size = new Size(200, 100);
            var spots = WidgetLayout.Arrange(new[]
            {
                new WidgetLayoutItem(WidgetSlot.Cpu, size, new Point(-3000, 100)),
                new WidgetLayoutItem(WidgetSlot.Gpu, size, new Point(-3000, 150)),
            }, TwoMonitors);

            Assert.Equal(new Rectangle(-3000, 100, 300, 150), spots[WidgetSlot.Cpu]);
            Assert.Equal(new Rectangle(-3000, 100 + 150 + 21, 300, 150), spots[WidgetSlot.Gpu]);
        }

        [Fact]
        public void FullMonitor_SpillsOverToTheNextOne()
        {
            var small = new WidgetArea(new Rectangle(0, 0, 500, 400), new Rectangle(0, 0, 500, 400), 1f);
            var second = new WidgetArea(new Rectangle(500, 0, 800, 600), new Rectangle(500, 0, 800, 600), 1f);
            var size = new Size(400, 300);
            var spots = WidgetLayout.Arrange(new[]
            {
                new WidgetLayoutItem(WidgetSlot.Cpu, size, new Point(0, 0)),
                new WidgetLayoutItem(WidgetSlot.Gpu, size, new Point(20, 20)),
            }, new[] { small, second });

            Assert.True(small.Working.Contains(spots[WidgetSlot.Cpu]));
            Assert.True(second.Working.Contains(spots[WidgetSlot.Gpu]));
        }

        [Fact]
        public void NoRoomAnywhere_StillOnScreen()
        {
            var tiny = new[] { new WidgetArea(new Rectangle(0, 0, 300, 340), new Rectangle(0, 0, 300, 340), 1f) };
            var spots = WidgetLayout.Arrange(Items(DesktopWidgetStyle.Bento, _ => null), tiny);
            Assert.Equal(6, spots.Count);
            Assert.All(spots.Values, r => Assert.True(tiny[0].Working.Contains(r)));
        }

        private sealed class FakeWidget : IArrangeableWidget
        {
            public WidgetSlot Slot { get; init; }
            public Size BaseSize { get; set; }
            public float WidgetScale { get; init; } = 1f;
            public Point? SavedLocation { get; set; }
            public bool IsDragging { get; set; }
            public bool IsDisposed => false;
            public Rectangle Bounds { get; set; }
            public void PlaceAt(Point location) => Bounds = new Rectangle(location, BaseSize);
        }

        private static FakeWidget Fake(WidgetSlot slot, int x, int y) =>
            new() { Slot = slot, BaseSize = new Size(194, 74), SavedLocation = new Point(x, y) };

        [Fact]
        public void Manager_BiggerStyleAndBack_ReturnsToTheUsersSpots()
        {
            var cpu = Fake(WidgetSlot.Cpu, 1000, 100);
            var gpu = Fake(WidgetSlot.Gpu, 1000, 180);
            var widgets = new List<IArrangeableWidget> { cpu, gpu };
            var manager = new WidgetLayoutManager(() => { }, () => widgets, () => TwoMonitors);
            manager.Update();

            cpu.BaseSize = gpu.BaseSize = new Size(272, 326);
            manager.Update();
            Assert.False(cpu.Bounds.IntersectsWith(gpu.Bounds));
            Assert.Equal(new Point(1000, 180), gpu.SavedLocation);

            cpu.BaseSize = gpu.BaseSize = new Size(194, 74);
            manager.Update();
            Assert.Equal(new Point(1000, 100), cpu.Bounds.Location);
            Assert.Equal(new Point(1000, 180), gpu.Bounds.Location);
        }

        [Fact]
        public void Manager_NewWidgetGoesAroundTheOthers_AndHidingMovesNothing()
        {
            var cpu = Fake(WidgetSlot.Cpu, 1000, 100);
            var gpu = Fake(WidgetSlot.Gpu, 1000, 90); // Sorts first, but arrives second.
            var widgets = new List<IArrangeableWidget> { cpu };
            var manager = new WidgetLayoutManager(() => { }, () => widgets, () => TwoMonitors);
            manager.Update();
            widgets.Add(gpu);
            manager.Update();

            Assert.Equal(new Point(1000, 100), cpu.Bounds.Location);
            Assert.False(cpu.Bounds.IntersectsWith(gpu.Bounds));

            var before = gpu.Bounds;
            widgets.Remove(cpu);
            manager.Update();
            manager.Update();
            Assert.Equal(before, gpu.Bounds);
        }

        [Fact]
        public void Manager_DroppedOnAnother_SlidesAsideAndIsSaved()
        {
            var cpu = Fake(WidgetSlot.Cpu, 1000, 100);
            var gpu = Fake(WidgetSlot.Gpu, 1500, 100);
            var widgets = new List<IArrangeableWidget> { cpu, gpu };
            int saves = 0;
            var manager = new WidgetLayoutManager(() => saves++, () => widgets, () => TwoMonitors);
            manager.Update();

            gpu.SavedLocation = new Point(1010, 130);
            gpu.PlaceAt(new Point(1010, 130));
            manager.OnDropped(gpu);

            Assert.Equal(new Point(1000, 100), cpu.Bounds.Location);
            Assert.False(cpu.Bounds.IntersectsWith(gpu.Bounds));
            Assert.Equal(gpu.Bounds.Location, gpu.SavedLocation);
            Assert.Equal(1, saves);
        }

        [Fact]
        public void Manager_SpotTakenByADrop_KeepsTheMovedWidgetWhereItIs()
        {
            var cpu = Fake(WidgetSlot.Cpu, 1000, 100);
            var gpu = Fake(WidgetSlot.Gpu, 1000, 180);
            var widgets = new List<IArrangeableWidget> { cpu, gpu };
            var manager = new WidgetLayoutManager(() => { }, () => widgets, () => TwoMonitors);
            cpu.BaseSize = gpu.BaseSize = new Size(272, 326);
            manager.Update();
            var gpuSpot = gpu.Bounds;

            cpu.SavedLocation = new Point(2000, 500);
            cpu.PlaceAt(new Point(2000, 500));
            manager.OnDropped(cpu);
            Assert.Equal(new Point(1000, 180), gpu.SavedLocation); // Not in the way.

            cpu.SavedLocation = new Point(1000, 90);
            cpu.PlaceAt(new Point(1000, 90));
            manager.OnDropped(cpu);
            Assert.Equal(gpuSpot, gpu.Bounds);
            Assert.Equal(gpuSpot.Location, gpu.SavedLocation);

            manager.Update(force: true);
            Assert.Equal(gpuSpot, gpu.Bounds);
        }

        [Fact]
        public void Manager_LeavesEverythingAloneDuringADrag()
        {
            var cpu = Fake(WidgetSlot.Cpu, 1000, 100);
            var manager = new WidgetLayoutManager(() => { }, () => new[] { cpu }, () => TwoMonitors);
            manager.Update();
            cpu.IsDragging = true;
            cpu.Bounds = new Rectangle(50, 50, 194, 74);
            manager.Update(force: true);
            Assert.Equal(new Point(50, 50), cpu.Bounds.Location);
        }
    }
}

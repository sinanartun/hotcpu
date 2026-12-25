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
                    .Select(i => i with { BaseSize = WidgetLayout.Scale(i.BaseSize, scale) }).ToList();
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
                    .Select(i => i with { BaseSize = WidgetLayout.Scale(i.BaseSize, scale) });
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
            public Rectangle? SavedBounds { get; set; }
            public bool IsDragging { get; set; }
            public bool IsDisposed => false;
            public Rectangle Bounds { get; set; }
            public void PlaceAt(Point location) => Bounds = new Rectangle(location, BaseSize);
        }

        private static IReadOnlyDictionary<WidgetSlot, Rectangle> NoArrangement() => new Dictionary<WidgetSlot, Rectangle>();

        private static FakeWidget Fake(WidgetSlot slot, int x, int y) =>
            new() { Slot = slot, BaseSize = new Size(194, 74), SavedBounds = new Rectangle(x, y, 194, 74) };

        [Fact]
        public void Manager_BiggerStyleAndBack_ReturnsToTheUsersSpots()
        {
            var cpu = Fake(WidgetSlot.Cpu, 1000, 100);
            var gpu = Fake(WidgetSlot.Gpu, 1000, 180);
            var widgets = new List<IArrangeableWidget> { cpu, gpu };
            var manager = new WidgetLayoutManager(() => { }, () => widgets, NoArrangement, () => TwoMonitors);
            manager.Update();

            cpu.BaseSize = gpu.BaseSize = new Size(272, 326);
            manager.Update();
            Assert.False(cpu.Bounds.IntersectsWith(gpu.Bounds));
            Assert.Equal(new Point(1000, 180), gpu.SavedBounds?.Location);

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
            var manager = new WidgetLayoutManager(() => { }, () => widgets, NoArrangement, () => TwoMonitors);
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
            var manager = new WidgetLayoutManager(() => saves++, () => widgets, NoArrangement, () => TwoMonitors);
            manager.Update();

            gpu.SavedBounds = new Rectangle(1010, 130, 194, 74);
            gpu.PlaceAt(new Point(1010, 130));
            manager.OnDropped(gpu);

            Assert.Equal(new Point(1000, 100), cpu.Bounds.Location);
            Assert.False(cpu.Bounds.IntersectsWith(gpu.Bounds));
            Assert.Equal(gpu.Bounds.Location, gpu.SavedBounds?.Location);
            Assert.Equal(1, saves);
        }

        [Fact]
        public void Manager_SpotTakenByADrop_KeepsTheMovedWidgetWhereItIs()
        {
            var cpu = Fake(WidgetSlot.Cpu, 1000, 100);
            var gpu = Fake(WidgetSlot.Gpu, 1000, 180);
            var widgets = new List<IArrangeableWidget> { cpu, gpu };
            var manager = new WidgetLayoutManager(() => { }, () => widgets, NoArrangement, () => TwoMonitors);
            cpu.BaseSize = gpu.BaseSize = new Size(272, 326);
            manager.Update();
            var gpuSpot = gpu.Bounds;

            cpu.SavedBounds = new Rectangle(2000, 500, 194, 74);
            cpu.PlaceAt(new Point(2000, 500));
            manager.OnDropped(cpu);
            Assert.Equal(new Point(1000, 180), gpu.SavedBounds?.Location); // Not in the way.

            cpu.SavedBounds = new Rectangle(1000, 90, 194, 74);
            cpu.PlaceAt(new Point(1000, 90));
            manager.OnDropped(cpu);
            Assert.Equal(gpuSpot, gpu.Bounds);
            Assert.Equal(gpuSpot.Location, gpu.SavedBounds?.Location);

            manager.Update(force: true);
            Assert.Equal(gpuSpot, gpu.Bounds);
        }

        [Fact]
        public void Manager_LeavesEverythingAloneDuringADrag()
        {
            var cpu = Fake(WidgetSlot.Cpu, 1000, 100);
            var manager = new WidgetLayoutManager(() => { }, () => new[] { cpu }, NoArrangement, () => TwoMonitors);
            manager.Update();
            cpu.IsDragging = true;
            cpu.Bounds = new Rectangle(50, 50, 194, 74);
            manager.Update(force: true);
            Assert.Equal(new Point(50, 50), cpu.Bounds.Location);
        }

        // A real layout: Bento widgets at the right edge, nearly touching.
        private static readonly Dictionary<WidgetSlot, Rectangle> BentoArrangement = new()
        {
            [WidgetSlot.Cost] = new(2898, 10, 220, 214),
            [WidgetSlot.Gpu] = new(3122, 14, 218, 260),
            [WidgetSlot.Network] = new(3119, 278, 221, 198),
            [WidgetSlot.Ram] = new(3118, 479, 221, 188),
            [WidgetSlot.Cpu] = new(3118, 668, 217, 260),
        };

        [Fact]
        public void NewStyle_LinesUpLikeTheUsersArrangement_WithoutGaps()
        {
            foreach (var style in Enum.GetValues<DesktopWidgetStyle>())
            {
                var items = Items(style, _ => null).Where(i => i.Slot != WidgetSlot.Disk).ToList();
                var spots = WidgetLayout.Arrange(items, TwoMonitors, BentoArrangement);
                AssertTidy(spots, TwoMonitors, style.ToString());
                Assert.Equal(3340, spots[WidgetSlot.Gpu].Right); // The edge the group kept to.
                Assert.Equal(10, spots[WidgetSlot.Gpu].Top);
                Assert.Equal(10, spots[WidgetSlot.Cost].Top);
                Assert.True(spots[WidgetSlot.Cost].Right < spots[WidgetSlot.Gpu].Left);

                var column = new[] { WidgetSlot.Gpu, WidgetSlot.Network, WidgetSlot.Ram, WidgetSlot.Cpu }.Select(s => spots[s]).ToList();
                for (int i = 1; i < column.Count; i++)
                {
                    Assert.Equal(column[0].Right, column[i].Right);
                    Assert.Equal(WidgetLayout.Gap, column[i].Top - column[i - 1].Bottom);
                }
            }
        }

        [Fact]
        public void EveryStyle_DefaultSpots_HaveEvenGaps()
        {
            foreach (var style in Enum.GetValues<DesktopWidgetStyle>())
            {
                var spots = WidgetLayout.Arrange(Items(style, _ => null), TwoMonitors);
                Assert.Equal(WidgetLayout.Gap, spots[WidgetSlot.Gpu].Top - spots[WidgetSlot.Cpu].Bottom);
                Assert.Equal(WidgetLayout.Gap, spots[WidgetSlot.Ram].Top - spots[WidgetSlot.Cost].Bottom);
                Assert.Equal(WidgetLayout.Gap, spots[WidgetSlot.Network].Top - spots[WidgetSlot.Ram].Bottom);
            }
        }

        [Fact]
        public void SeparateGroups_KeepToTheirOwnCorners_OnTheirMonitor()
        {
            var arrangement = new Dictionary<WidgetSlot, Rectangle>
            {
                [WidgetSlot.Cpu] = new(20, 20, 272, 326),
                [WidgetSlot.Gpu] = new(20, 360, 272, 326),
                [WidgetSlot.Ram] = new(3150, 1140, 276, 236),
                [WidgetSlot.Disk] = new(-3800, 30, 414, 354),
            };
            var items = Items(DesktopWidgetStyle.Minimal, _ => null).Where(i => arrangement.ContainsKey(i.Slot)).ToList();
            var spots = WidgetLayout.Arrange(items, TwoMonitors, arrangement);

            Assert.Equal(new Rectangle(20, 20, 194, 74), spots[WidgetSlot.Cpu]);
            Assert.Equal(new Rectangle(20, 20 + 74 + WidgetLayout.Gap, 194, 74), spots[WidgetSlot.Gpu]);
            Assert.Equal((3426, 1376), (spots[WidgetSlot.Ram].Right, spots[WidgetSlot.Ram].Bottom));
            Assert.Equal(new Rectangle(-3800, 30, 291, 111), spots[WidgetSlot.Disk]);
        }

        [Fact]
        public void ColumnThatGetsTooTall_GoesOnInTheNextOne()
        {
            var minimal = MinimalColumn.ToDictionary(p => p.Key, p => new Rectangle(p.Value, new Size(194, 74)));
            var spots = WidgetLayout.Arrange(Items(DesktopWidgetStyle.Bento, _ => null), TwoMonitors, minimal);
            AssertTidy(spots, TwoMonitors, "Bento");
            Assert.Equal(2, spots.Values.Select(r => r.Right).Distinct().Count());
        }

        [Fact]
        public void RandomArrangements_NoOverlap()
        {
            var random = new Random(54321);
            var styles = Enum.GetValues<DesktopWidgetStyle>();
            for (int i = 0; i < 3000; i++)
            {
                int spread = i % 2 == 0 ? 900 : 7000;
                var arrangement = Items(styles[random.Next(styles.Length)], _ => null)
                    .Where(_ => random.Next(6) != 0)
                    .ToDictionary(w => w.Slot, w => new Rectangle(
                        new Point(random.Next(spread) - spread / 2, random.Next(1500) - 50), w.BaseSize));
                var style = styles[random.Next(styles.Length)];
                var items = Items(style, s => random.Next(4) == 0 ? new Point(random.Next(-3840, 3300), random.Next(1300)) : null);
                var spots = WidgetLayout.Arrange(items, TwoMonitors, arrangement);
                Assert.Equal(6, spots.Count);
                AssertTidy(spots, TwoMonitors, $"round {i} {style}");
            }
        }

        [Fact]
        public void Manager_EveryStyleKeepsItsOwnSpots()
        {
            var settings = new AppSettings { WidgetStyle = "Bento" };
            var widgets = new[] { new SettingsWidget(settings, WidgetSlot.Cpu), new SettingsWidget(settings, WidgetSlot.Gpu) };
            var (cpu, gpu) = (widgets[0], widgets[1]);
            var manager = new WidgetLayoutManager(() => { }, () => widgets, settings.GetArrangedSpots, () => TwoMonitors);
            manager.Update();

            void Drag(SettingsWidget w, int x, int y)
            {
                w.PlaceAt(new Point(x, y));
                w.SavedBounds = w.Bounds;
                manager.OnDropped(w);
            }
            Rectangle[] Use(string style)
            {
                settings.WidgetStyle = style;
                manager.Update();
                return widgets.Select(w => w.Bounds).ToArray();
            }

            Drag(cpu, 100, 50);
            Drag(gpu, 104, 380);
            var bento = Use("Bento");

            // No spots here yet: lined up at the same corner.
            var minimal = Use("Minimal");
            Assert.Equal(new Point(100, 50), minimal[0].Location);
            Assert.Equal(new Point(100, 50 + 74 + WidgetLayout.Gap), minimal[1].Location);
            Assert.Null(cpu.SavedBounds);

            Drag(gpu, 900, 600);
            minimal = Use("Minimal");
            Assert.Equal(new Point(900, 600), minimal[1].Location);
            Assert.Equal(new Point(100, 50), minimal[0].Location);

            Assert.Equal(bento, Use("Bento"));
            Use("Gauge");
            Assert.Equal(minimal, Use("Minimal"));
            Assert.Equal(bento, Use("Bento"));

            // A reset puts only the current style back to the default places.
            Use("Minimal");
            settings.ResetWidgetSpots();
            Assert.Equal(Ultrawide.Working.Right - 20, Use("Minimal")[0].Right);
            Assert.Equal(bento, Use("Bento"));

            // Also in a style that only followed the arrangement of another one.
            Drag(cpu, 120, 60);
            bento = Use("Bento");
            Assert.True(Use("Gauge")[0].Right < 1000);
            settings.ResetWidgetSpots();
            Assert.Equal(Ultrawide.Working.Right - 20, Use("Gauge")[0].Right);
            Assert.Equal(bento, Use("Bento"));
        }

        [Fact]
        public void Manager_AutomaticWidgetsCloseTheGapWhenOneIsHidden()
        {
            var settings = new AppSettings { WidgetStyle = "Minimal" };
            var ram = new SettingsWidget(settings, WidgetSlot.Ram);
            var widgets = new List<IArrangeableWidget> { new SettingsWidget(settings, WidgetSlot.Cost), ram };
            var manager = new WidgetLayoutManager(() => { }, () => widgets, settings.GetArrangedSpots, () => TwoMonitors);
            manager.Update();
            Assert.Equal(20 + 74 + WidgetLayout.Gap, ram.Bounds.Top);
            widgets.RemoveAt(0);
            manager.Update();
            Assert.Equal(20, ram.Bounds.Top);
        }

        [Fact]
        public void Manager_PositionsFromAnOlderVersion_StayAndGetTheirSize()
        {
            var settings = new AppSettings { WidgetStyle = "Minimal", CpuWidgetX = 1000, CpuWidgetY = 100, GpuWidgetX = -500, GpuWidgetY = 7 };
            settings.Sanitize();
            Assert.Null(settings.CpuWidgetX);
            var cpu = new SettingsWidget(settings, WidgetSlot.Cpu);
            int saves = 0;
            var manager = new WidgetLayoutManager(() => saves++, () => new[] { cpu }, settings.GetArrangedSpots, () => TwoMonitors);
            manager.Update();
            manager.Update();

            Assert.Equal(new Rectangle(1000, 100, 194, 74), cpu.Bounds);
            Assert.Equal(cpu.Bounds, cpu.SavedBounds);
            Assert.Equal(new Rectangle(-500, 7, 0, 0), settings.GetWidgetSpot(WidgetSlot.Gpu));
            Assert.Equal(1, saves);
        }

        [Fact]
        public void Manager_PositionsFromAnOlderVersion_NewWidgetIsLinedUpAtOnce()
        {
            var settings = new AppSettings { WidgetStyle = "Minimal", CpuWidgetX = 1000, CpuWidgetY = 100, CostWidgetX = 1000, CostWidgetY = 200 };
            settings.Sanitize();
            var ram = new SettingsWidget(settings, WidgetSlot.Ram);
            var widgets = new[] { new SettingsWidget(settings, WidgetSlot.Cpu), new SettingsWidget(settings, WidgetSlot.Cost), ram };
            var manager = new WidgetLayoutManager(() => { }, () => widgets, settings.GetArrangedSpots, () => TwoMonitors);
            manager.Update();
            var first = ram.Bounds;
            Assert.Equal(1000, first.X);

            manager.Update(force: true);
            Assert.Equal(first, ram.Bounds);
        }

        [Fact]
        public void Settings_WidgetSpots_SurviveSavingAndRepair()
        {
            var settings = new AppSettings { WidgetStyle = "compact" };
            settings.SetWidgetSpot(WidgetSlot.Disk, new Rectangle(-1700, 40, 288, 102));
            settings.WidgetPositions["Gauge"] = null!;
            settings.WidgetPositions["Pillar"] = new() { ["Cpu"] = null!, ["Gpu"] = new WidgetSpot { X = int.MaxValue, Width = -5 } };
            settings.Sanitize();
            var loaded = System.Text.Json.JsonSerializer.Deserialize<AppSettings>(System.Text.Json.JsonSerializer.Serialize(settings))!;

            Assert.Equal(new Rectangle(-1700, 40, 288, 102), loaded.GetWidgetSpot(WidgetSlot.Disk));
            Assert.Equal(new[] { WidgetSlot.Disk }, loaded.GetArrangedSpots().Keys);
            Assert.False(loaded.WidgetPositions.ContainsKey("Gauge"));
            Assert.Equal(new Rectangle(100_000, 0, 0, 0), Assert.Single(loaded.WidgetPositions["Pillar"]).Value.Bounds);
        }

        /// <summary>A widget that keeps its spots in the settings, like the real ones.</summary>
        private sealed class SettingsWidget : IArrangeableWidget
        {
            private readonly AppSettings _settings;
            public SettingsWidget(AppSettings settings, WidgetSlot slot) => (_settings, Slot) = (settings, slot);
            public WidgetSlot Slot { get; }
            public Size BaseSize => SizeOf(Slot, DesktopWidgetForm.ParseStyle(_settings.WidgetStyle));
            public Rectangle? SavedBounds
            {
                get => _settings.GetWidgetSpot(Slot);
                set => _settings.SetWidgetSpot(Slot, value);
            }
            public bool IsDragging => false;
            public bool IsDisposed => false;
            public Rectangle Bounds { get; private set; }
            public void PlaceAt(Point location) => Bounds = new Rectangle(location, BaseSize);
        }
    }
}

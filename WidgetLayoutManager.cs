using System;
using System.Collections.Generic;
using System.Drawing;
using System.Linq;
using System.Runtime.InteropServices;
using System.Windows.Forms;
using HotCPU.Helpers;

namespace HotCPU
{
    /// <summary>A desktop widget window that <see cref="WidgetLayoutManager"/> can position.</summary>
    internal interface IArrangeableWidget
    {
        WidgetSlot Slot { get; }
        /// <summary>Size in the current style and widget scale, at 96 DPI.</summary>
        Size BaseSize { get; }
        /// <summary>The size chosen in Settings (1 = 100%), without the Windows display scaling.</summary>
        float WidgetScale { get; }
        /// <summary>The spot the user dragged it to; null for the default spot.</summary>
        Point? SavedLocation { get; set; }
        bool IsDragging { get; }
        bool IsDisposed { get; }
        Rectangle Bounds { get; }
        void PlaceAt(Point location);
    }

    /// <summary>
    /// Keeps the desktop widgets from covering each other. The spots the user
    /// chose stay in the settings; a widget that has to make room is only moved
    /// on screen, so it returns when the style gets smaller again.
    /// </summary>
    internal sealed class WidgetLayoutManager
    {
        private readonly Action _saveSettings;
        private readonly Func<IEnumerable<IArrangeableWidget>> _getShownWidgets;
        private readonly Func<IReadOnlyList<WidgetArea>> _getAreas;

        // What the last arrangement was based on.
        private Dictionary<WidgetSlot, (Size Size, Point? Saved)> _arranged = new();
        private IReadOnlyList<WidgetArea> _arrangedAreas = Array.Empty<WidgetArea>();

        public WidgetLayoutManager(
            Action saveSettings,
            Func<IEnumerable<IArrangeableWidget>> getShownWidgets,
            Func<IReadOnlyList<WidgetArea>>? getAreas = null)
        {
            _saveSettings = saveSettings;
            _getShownWidgets = getShownWidgets;
            _getAreas = getAreas ?? GetScreenAreas;
        }

        /// <summary>
        /// Call after anything that may change the widgets. Does nothing when
        /// nothing relevant changed; a newly shown widget is fitted in around
        /// the others; a new style, size or position arranges all of them.
        /// </summary>
        /// <param name="force">Arrange all of them even when nothing changed.</param>
        public void Update(bool force = false)
        {
            var widgets = GetWidgets();
            if (widgets.Any(w => w.IsDragging)) return;

            var areas = _getAreas();
            bool all = force
                || !areas.SequenceEqual(_arrangedAreas)
                || widgets.Any(w => _arranged.TryGetValue(w.Slot, out var last) && last != Describe(w));

            var items = widgets.Select(w => new WidgetLayoutItem(
                w.Slot, w.BaseSize, w.SavedLocation,
                !all && _arranged.ContainsKey(w.Slot) ? w.Bounds : null, w.WidgetScale)).ToList();

            if (items.Any(i => i.Pinned is null))
            {
                var spots = WidgetLayout.Arrange(items, areas);
                foreach (var item in items.Where(i => i.Pinned is null))
                {
                    if (spots.TryGetValue(item.Slot, out var spot))
                        widgets.First(w => w.Slot == item.Slot).PlaceAt(spot.Location);
                }
            }
            Remember(widgets, areas);
        }

        /// <summary>
        /// The user dropped a widget: if it landed on another one, it slides to
        /// the nearest free spot. The other widgets stay where they are.
        /// </summary>
        public void OnDropped(IArrangeableWidget dropped)
        {
            var widgets = GetWidgets();
            var areas = _getAreas();
            var items = widgets.Select(w => new WidgetLayoutItem(
                w.Slot, w.BaseSize, w.SavedLocation, w == dropped ? null : w.Bounds, w.WidgetScale)).ToList();

            if (WidgetLayout.Arrange(items, areas).TryGetValue(dropped.Slot, out var spot))
            {
                dropped.PlaceAt(spot.Location);
                dropped.SavedLocation = spot.Location;

                // A widget that had made room can now have its own spot taken by
                // the dropped one. Then its current place becomes its spot.
                foreach (var w in widgets.Where(w => w != dropped))
                {
                    if (w.SavedLocation is Point saved && new Rectangle(saved, w.Bounds.Size).IntersectsWith(spot))
                        w.SavedLocation = w.Bounds.Location;
                }
                _saveSettings();
            }
            Remember(widgets, areas);
        }

        private List<IArrangeableWidget> GetWidgets() =>
            _getShownWidgets().Where(w => !w.IsDisposed).ToList();

        private void Remember(List<IArrangeableWidget> widgets, IReadOnlyList<WidgetArea> areas)
        {
            _arranged = widgets.ToDictionary(w => w.Slot, Describe);
            _arrangedAreas = areas;
        }

        private static (Size, Point?) Describe(IArrangeableWidget w) => (w.BaseSize, w.SavedLocation);

        internal static IReadOnlyList<WidgetArea> GetScreenAreas() => Screen.AllScreens
            .OrderByDescending(s => s.Primary)
            .Select(s => new WidgetArea(s.Bounds, s.WorkingArea, GetScale(s)))
            .ToList();

        private static float GetScale(Screen screen)
        {
            try
            {
                var center = new POINT { X = screen.Bounds.X + screen.Bounds.Width / 2, Y = screen.Bounds.Y + screen.Bounds.Height / 2 };
                var monitor = MonitorFromPoint(center, MONITOR_DEFAULTTONEAREST);
                if (GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, out uint dpi, out _) == 0 && dpi > 0)
                    return dpi / 96f;
            }
            catch (Exception ex) when (ex is DllNotFoundException or EntryPointNotFoundException) { }
            return 1f;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct POINT { public int X, Y; }

        private const uint MONITOR_DEFAULTTONEAREST = 2;
        private const int MDT_EFFECTIVE_DPI = 0;

        [DllImport("user32.dll")]
        private static extern IntPtr MonitorFromPoint(POINT pt, uint flags);

        [DllImport("shcore.dll")]
        private static extern int GetDpiForMonitor(IntPtr monitor, int type, out uint dpiX, out uint dpiY);
    }
}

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
        /// <summary>
        /// Where the user put it in the current style; null to place it automatically.
        /// The size is empty when an older version saved the position.
        /// </summary>
        Rectangle? SavedBounds { get; set; }
        bool IsDragging { get; }
        bool IsDisposed { get; }
        Rectangle Bounds { get; }
        void PlaceAt(Point location);
    }

    /// <summary>
    /// Keeps the desktop widgets from covering each other. The spots the user
    /// chose stay in the settings; a widget that has to make room is only moved
    /// on screen, so it returns when there is room again. Every style has its own
    /// spots; in a style without any, the widgets are lined up like in the
    /// user's latest arrangement.
    /// </summary>
    internal sealed class WidgetLayoutManager
    {
        private readonly Action _saveSettings;
        private readonly Func<IEnumerable<IArrangeableWidget>> _getShownWidgets;
        private readonly Func<IReadOnlyDictionary<WidgetSlot, Rectangle>> _getArrangement;
        private readonly Func<IReadOnlyList<WidgetArea>> _getAreas;

        // What the last arrangement was based on.
        private Dictionary<WidgetSlot, (Size Size, Point? Saved)> _arranged = new();
        private IReadOnlyList<WidgetArea> _arrangedAreas = Array.Empty<WidgetArea>();

        public WidgetLayoutManager(
            Action saveSettings,
            Func<IEnumerable<IArrangeableWidget>> getShownWidgets,
            Func<IReadOnlyDictionary<WidgetSlot, Rectangle>> getArrangement,
            Func<IReadOnlyList<WidgetArea>>? getAreas = null)
        {
            _saveSettings = saveSettings;
            _getShownWidgets = getShownWidgets;
            _getArrangement = getArrangement;
            _getAreas = getAreas ?? GetScreenAreas;
        }

        /// <summary>
        /// Call after anything that may change the widgets. Widgets the user
        /// placed stay put unless the style, a size or a position changed; the
        /// others are lined up again, so hiding or showing one leaves no gap.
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

            Place(widgets, areas, all);
            // Without the sizes, widgets that have no spot could not be lined up right.
            if (AddMissingSizes(widgets) && widgets.Any(w => w.SavedBounds is null))
                Place(widgets, areas, all);
            Remember(widgets, areas);
        }

        private void Place(List<IArrangeableWidget> widgets, IReadOnlyList<WidgetArea> areas, bool all)
        {
            var items = widgets.Select(w => new WidgetLayoutItem(
                w.Slot, w.BaseSize, w.SavedBounds?.Location,
                !all && w.SavedBounds is not null && _arranged.ContainsKey(w.Slot) ? w.Bounds : null)).ToList();

            if (items.Any(i => i.Pinned is null))
            {
                var spots = WidgetLayout.Arrange(items, areas, _getArrangement());
                foreach (var item in items.Where(i => i.Pinned is null))
                {
                    var widget = widgets.First(w => w.Slot == item.Slot);
                    if (spots.TryGetValue(item.Slot, out var spot) && widget.Bounds != spot)
                        widget.PlaceAt(spot.Location);
                }
            }
        }

        /// <summary>
        /// The user dropped a widget: if it landed on another one, it slides to
        /// the nearest free spot. The other widgets stay where they are, and
        /// the whole arrangement is kept for this style.
        /// </summary>
        public void OnDropped(IArrangeableWidget dropped)
        {
            var widgets = GetWidgets();
            var areas = _getAreas();
            var items = widgets.Select(w => new WidgetLayoutItem(
                w.Slot, w.BaseSize, w.SavedBounds?.Location, w == dropped ? null : w.Bounds)).ToList();

            if (WidgetLayout.Arrange(items, areas, _getArrangement()).TryGetValue(dropped.Slot, out var spot))
            {
                dropped.PlaceAt(spot.Location);
                dropped.SavedBounds = spot;

                // A widget that had made room can now have its own spot taken by
                // the dropped one. Then its current place becomes its spot, as
                // for a widget that was placed automatically until now.
                foreach (var w in widgets.Where(w => w != dropped))
                {
                    if (w.SavedBounds is not Rectangle saved || new Rectangle(saved.Location, w.Bounds.Size).IntersectsWith(spot))
                        w.SavedBounds = w.Bounds;
                }
                _saveSettings();
            }
            Remember(widgets, areas);
        }

        /// <summary>
        /// Older versions saved only the position. The size is needed to line up
        /// other styles, and only the widget knows it.
        /// </summary>
        private bool AddMissingSizes(List<IArrangeableWidget> widgets)
        {
            bool added = false;
            foreach (var w in widgets)
            {
                if (w.SavedBounds is not Rectangle saved || !saved.Size.IsEmpty) continue;
                w.SavedBounds = new Rectangle(saved.Location, w.Bounds.Size);
                added = true;
            }
            if (added) _saveSettings();
            return added;
        }

        private List<IArrangeableWidget> GetWidgets() =>
            _getShownWidgets().Where(w => !w.IsDisposed).ToList();

        private void Remember(List<IArrangeableWidget> widgets, IReadOnlyList<WidgetArea> areas)
        {
            _arranged = widgets.ToDictionary(w => w.Slot, Describe);
            _arrangedAreas = areas;
        }

        private static (Size, Point?) Describe(IArrangeableWidget w) => (w.BaseSize, w.SavedBounds?.Location);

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

using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace HotCPU
{
    public class SplashForm : Form
    {
        private const int FrameSize = 256;
        private const int Columns = 8;
        private const int FrameCount = 32;
        private const int DurationMs = 1000;
        internal const string DefaultAnimation = "SplashOnDark.png";
        private const string LightBackgroundAnimation = "Splash.png";

        // Include each line's full motion in both Blender renders.
        private static readonly Rectangle[] TextAreas =
        {
            new(124, 65, 123, 42), // HOT
            new(122, 126, 117, 41), // CPU
            new(66, 217, 177, 27) // hotcpu.github.rocks
        };

        private readonly System.Windows.Forms.Timer _timer = new() { Interval = 15 };
        private readonly Stopwatch _clock = new();
        private IntPtr _sourceDc;
        private IntPtr _bitmap;
        private IntPtr _originalBitmap;
        private int _currentFrame;
        private bool _animated;

        public SplashForm()
        {
            FormBorderStyle = FormBorderStyle.None;
            StartPosition = FormStartPosition.CenterScreen;
            Size = new Size(FrameSize, FrameSize);
            ShowInTaskbar = false;
            _timer.Tick += AdvanceFrame;
        }

        // A layered window preserves partially transparent edges and fades.
        protected override CreateParams CreateParams
        {
            get
            {
                const int WS_EX_LAYERED = 0x80000;
                var parameters = base.CreateParams;
                parameters.ExStyle |= WS_EX_LAYERED;
                return parameters;
            }
        }

        protected override void OnLoad(EventArgs e)
        {
            base.OnLoad(e);
            _animated = TryLoadBitmap(DefaultAnimation, animated: true)
                || TryLoadBitmap(LightBackgroundAnimation, animated: true);
            if (!_animated && !TryLoadBitmap("LogoLight256.png", animated: false))
            {
                Close();
                return;
            }

            // Select the whole sheet once. Only the source origin changes per frame.
            _sourceDc = CreateCompatibleDC(IntPtr.Zero);
            if (_sourceDc == IntPtr.Zero ||
                (_originalBitmap = SelectObject(_sourceDc, _bitmap)) == IntPtr.Zero ||
                !ShowFrame(0))
            {
                Close();
            }
        }

        protected override void OnShown(EventArgs e)
        {
            base.OnShown(e);
            _clock.Start();
            _timer.Start();
        }

        private bool TryLoadBitmap(string fileName, bool animated)
        {
            try
            {
                using var image = new Bitmap(Path.Combine(AppContext.BaseDirectory, "Images", fileName));
                var expected = animated
                    ? new Size(Columns * FrameSize, FrameCount / Columns * FrameSize)
                    : new Size(FrameSize, FrameSize);
                if (image.Size != expected)
                    return false;

                if (fileName == DefaultAnimation)
                    AdaptToBackground(image, g => g.CopyFromScreen(Location, Point.Empty, new Size(FrameSize, FrameSize)));

                _bitmap = image.GetHbitmap(Color.FromArgb(0));
                return _bitmap != IntPtr.Zero;
            }
            catch (Exception)
            {
                // A missing or unreadable splash must never block the tray app.
                return false;
            }
        }

        internal static void AdaptToBackground(Bitmap sheet, Action<Graphics> capture)
        {
            try
            {
                // Sample before the window is visible. Keep the choice fixed during playback.
                using var background = new Bitmap(FrameSize, FrameSize);
                using (var graphics = Graphics.FromImage(background))
                    capture(graphics);

                ApplyContrast(sheet, background);
            }
            catch (Exception)
            {
                // If sampling fails, keep the white text for dark backgrounds.
            }
        }

        private static void ApplyContrast(Bitmap sheet, Bitmap background)
        {
            var darkText = TextAreas.Where(area => NeedsDarkText(background, area)).ToArray();
            if (darkText.Length == 0)
                return;

            using var alternate = new Bitmap(Path.Combine(AppContext.BaseDirectory, "Images", LightBackgroundAnimation));
            if (alternate.Size != sheet.Size)
                return;

            using var graphics = Graphics.FromImage(sheet);
            graphics.CompositingMode = CompositingMode.SourceCopy;
            graphics.InterpolationMode = InterpolationMode.NearestNeighbor;
            graphics.PixelOffsetMode = PixelOffsetMode.Half;
            for (int frame = 0; frame < FrameCount; frame++)
            {
                foreach (var area in darkText)
                {
                    var source = area;
                    source.Offset(frame % Columns * FrameSize, frame / Columns * FrameSize);
                    graphics.DrawImage(alternate, source, source, GraphicsUnit.Pixel);
                }
            }
        }

        private static bool NeedsDarkText(Bitmap background, Rectangle area)
        {
            static double Linear(byte channel)
            {
                double s = channel / 255.0;
                return s <= 0.04045 ? s / 12.92 : Math.Pow((s + 0.055) / 1.055, 2.4);
            }

            // Near-black and white have equal contrast at about 0.18 relative luminance.
            // Vote over a grid so a few bright or dark desktop details don't flip a line.
            int votes = 0;
            for (int y = area.Top + 2; y < area.Bottom; y += 5)
            for (int x = area.Left + 2; x < area.Right; x += 5)
            {
                var c = background.GetPixel(x, y);
                double luminance = 0.2126 * Linear(c.R) + 0.7152 * Linear(c.G) + 0.0722 * Linear(c.B);
                votes += luminance > 0.18 ? 1 : -1;
            }
            // Only a strict majority of bright samples overrides the default.
            return votes > 0;
        }

        private void AdvanceFrame(object? sender, EventArgs e)
        {
            long elapsed = _clock.ElapsedMilliseconds;
            if (elapsed >= DurationMs)
            {
                Close();
                return;
            }

            // Skip late frames rather than extending the startup delay.
            int frame = (int)(elapsed * FrameCount / DurationMs);
            if (_animated && frame != _currentFrame && !ShowFrame(frame))
                Close();
        }

        private bool ShowFrame(int frame)
        {
            const int ULW_ALPHA = 2;
            const byte AC_SRC_ALPHA = 1;
            var blend = new BlendFunction { SourceConstantAlpha = 255, AlphaFormat = AC_SRC_ALPHA };
            var source = new Point(frame % Columns * FrameSize, frame / Columns * FrameSize);
            var destination = Location;
            var size = new Size(FrameSize, FrameSize);
            _currentFrame = frame;
            return UpdateLayeredWindow(Handle, IntPtr.Zero, ref destination, ref size,
                _sourceDc, ref source, 0, ref blend, ULW_ALPHA);
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                _timer.Dispose();
                if (_sourceDc != IntPtr.Zero)
                {
                    if (_originalBitmap != IntPtr.Zero)
                        SelectObject(_sourceDc, _originalBitmap);
                    DeleteDC(_sourceDc);
                    _sourceDc = IntPtr.Zero;
                }
                if (_bitmap != IntPtr.Zero)
                {
                    DeleteObject(_bitmap);
                    _bitmap = IntPtr.Zero;
                }
            }
            base.Dispose(disposing);
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct BlendFunction
        {
            public byte BlendOp;
            public byte BlendFlags;
            public byte SourceConstantAlpha;
            public byte AlphaFormat;
        }

        [DllImport("user32.dll")]
        private static extern bool UpdateLayeredWindow(IntPtr window, IntPtr destinationDc,
            ref Point destination, ref Size size, IntPtr sourceDc, ref Point source,
            int colorKey, ref BlendFunction blend, int flags);

        [DllImport("gdi32.dll")]
        private static extern IntPtr CreateCompatibleDC(IntPtr dc);

        [DllImport("gdi32.dll")]
        private static extern IntPtr SelectObject(IntPtr dc, IntPtr bitmap);

        [DllImport("gdi32.dll")]
        private static extern bool DeleteObject(IntPtr bitmap);

        [DllImport("gdi32.dll")]
        private static extern bool DeleteDC(IntPtr dc);
    }
}

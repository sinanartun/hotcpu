using System;
using System.Collections.Generic;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;
using Xunit;

namespace HotCPU.Tests
{
    public class WidgetPaintTests
    {
        [Fact]
        public void FailedPaint_DoesNotEscape_AndTheNextPaintDrawsTheWidgetAgain() => OnUiThread(() =>
        {
            using var widget = new FlakyWidget { FailuresLeft = 1 };

            // Goes through Windows Forms' own paint handling, which draws the red cross.
            using var bitmap = new Bitmap(widget.Width, widget.Height);
            widget.DrawToBitmap(bitmap, new Rectangle(Point.Empty, widget.Size));
            widget.DrawToBitmap(bitmap, new Rectangle(Point.Empty, widget.Size));

            Assert.Equal(2, widget.Paints);
            Assert.Equal(Color.Lime.ToArgb(), bitmap.GetPixel(widget.Width / 2, widget.Height / 2).ToArgb());
        });

        [Fact]
        public void UiExceptions_AreStillHandled_AfterAnEarlierMessageLoopEnded() => OnUiThread(() =>
        {
            var caught = new List<Exception>();
            void Handle() => Program.HandleUiExceptions((ex, _) => caught.Add(ex));

            Handle();
            RunLoop(() => { });
            Handle();
            // The handler is called directly: without one, Windows Forms would open its error window and wait.
            RunLoop(() => Application.OnThreadException(new ExternalException("GDI+")));

            Assert.IsType<ExternalException>(Assert.Single(caught));
        });

        /// <summary>Like the splash screen and then the tray: a loop that ends by itself.</summary>
        private static void RunLoop(Action action)
        {
            using var context = new ApplicationContext();
            using var timer = new System.Windows.Forms.Timer { Interval = 1 };
            timer.Tick += (_, _) =>
            {
                timer.Stop();
                try { action(); }
                finally { context.ExitThread(); }
            };
            timer.Start();
            Application.Run(context);
        }

        private sealed class FlakyWidget : WidgetWindow
        {
            public FlakyWidget()
            {
                FormBorderStyle = FormBorderStyle.None;
                Size = new Size(200, 200);
            }

            public int FailuresLeft { get; set; }
            public int Paints { get; private set; }
            protected override string HoverText => "";

            protected override void PaintWidget(Graphics g)
            {
                Paints++;
                if (FailuresLeft-- > 0) throw new ExternalException("A generic error occurred in GDI+.");
                g.Clear(Color.Lime);
            }
        }

        private static void OnUiThread(Action action)
        {
            Exception? failure = null;
            var thread = new Thread(() =>
            {
                try { action(); }
                catch (Exception ex) { failure = ex; }
            });
            thread.SetApartmentState(ApartmentState.STA);
            thread.Start();
            thread.Join();
            if (failure != null) System.Runtime.ExceptionServices.ExceptionDispatchInfo.Throw(failure);
        }
    }
}

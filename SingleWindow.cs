using System;
using System.Windows.Forms;

namespace HotCPU
{
    /// <summary>
    /// A window that is open at most once. Asking for it again brings the open one to the front.
    /// </summary>
    internal sealed class SingleWindow<T> where T : Form
    {
        private T? _window;
        private bool _opening;

        /// <summary>The open window, or null.</summary>
        public T? Current => _window is { IsDisposed: false } ? _window : null;

        public void Show(Func<T> create)
        {
            // Building a window can let Windows deliver the second click of a double-click before
            // there is a window to bring to the front.
            if (_opening) return;

            if (Current is { } open)
            {
                open.BringToFront();
                open.Activate();
                return;
            }

            _opening = true;
            try
            {
                var window = create();
                window.FormClosed += (_, _) =>
                {
                    if (ReferenceEquals(_window, window)) _window = null;
                };
                _window = window;
                window.Show();
            }
            catch
            {
                // Otherwise a window that never appeared would count as open.
                _window?.Dispose();
                _window = null;
                throw;
            }
            finally
            {
                _opening = false;
            }
        }
    }
}

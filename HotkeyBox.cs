using System;
using System.Windows.Forms;

namespace HotCPU
{
    /// <summary>A box that takes the next key combination as a shortcut instead of typing it.</summary>
    internal sealed class HotkeyBox : TextBox
    {
        private HotkeyCombo? _combo;

        /// <summary>The user pressed a combination. It is only shown once <see cref="Combo"/> is set.</summary>
        public event Action<HotkeyCombo>? Captured;
        public event Action? Cleared;

        public HotkeyBox()
        {
            ReadOnly = true;
            ShortcutsEnabled = false;
        }

        public HotkeyCombo? Combo
        {
            get => _combo;
            set { _combo = value; Text = value?.ToString() ?? ""; }
        }

        protected override bool ProcessCmdKey(ref Message msg, Keys keyData)
        {
            var key = keyData & Keys.KeyCode;
            if (key is Keys.Tab or Keys.Escape or Keys.Enter) return base.ProcessCmdKey(ref msg, keyData);
            // Pressed on the way to the full combination.
            if (key is Keys.ControlKey or Keys.ShiftKey or Keys.Menu or Keys.LWin or Keys.RWin) return true;
            if (keyData is Keys.Back or Keys.Delete) { Cleared?.Invoke(); return true; }
            if (keyData == (Keys.Alt | Keys.F4)) return base.ProcessCmdKey(ref msg, keyData);
            Captured?.Invoke(HotkeyCombo.From(keyData));
            return true;
        }
    }
}

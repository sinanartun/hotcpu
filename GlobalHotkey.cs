using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows.Forms;

namespace HotCPU
{
    internal enum HotkeyProblem { None, NotAllowed, TypesCharacter }

    /// <summary>A key with its modifiers, written like "Ctrl+Alt+H" in the settings.</summary>
    internal readonly record struct HotkeyCombo(Keys Modifiers, Keys Key)
    {
        private static readonly (Keys Key, string Name)[] ModifierNames =
            { (Keys.Control, "Ctrl"), (Keys.Alt, "Alt"), (Keys.Shift, "Shift") };

        // Names that differ from the Keys enum, or have several names in it.
        private static readonly Dictionary<Keys, string> KeyNames = new()
        {
            [Keys.PageUp] = "PageUp", [Keys.PageDown] = "PageDown", [Keys.Pause] = "Pause", [Keys.Scroll] = "ScrollLock",
            [Keys.Insert] = "Insert", [Keys.Home] = "Home", [Keys.End] = "End",
            [Keys.Up] = "Up", [Keys.Down] = "Down", [Keys.Left] = "Left", [Keys.Right] = "Right",
        };

        public static HotkeyCombo From(Keys keyData) => new(keyData & Keys.Modifiers, keyData & Keys.KeyCode);

        public static HotkeyCombo? Parse(string? text)
        {
            var parts = (text ?? "").Split('+', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries);
            if (parts.Length == 0) return null;
            Keys modifiers = Keys.None;
            foreach (var part in parts[..^1])
            {
                var match = ModifierNames.FirstOrDefault(m => m.Name.Equals(part, StringComparison.OrdinalIgnoreCase));
                if (match.Name is null) return null;
                modifiers |= match.Key;
            }
            return FindKey(parts[^1]) is Keys key ? new(modifiers, key) : null;
        }

        private static Keys? FindKey(string name)
        {
            for (var k = Keys.D0; k <= Keys.Z; k++)
                if (NameOf(k) is string n && n.Equals(name, StringComparison.OrdinalIgnoreCase)) return k;
            for (var k = Keys.F1; k <= Keys.F24; k++)
                if (k.ToString().Equals(name, StringComparison.OrdinalIgnoreCase)) return k;
            foreach (var (k, n) in KeyNames)
                if (n.Equals(name, StringComparison.OrdinalIgnoreCase)) return k;
            return null;
        }

        private static string? NameOf(Keys key) => key switch
        {
            >= Keys.D0 and <= Keys.D9 => ((char)key).ToString(),
            >= Keys.A and <= Keys.Z => key.ToString(),
            >= Keys.F1 and <= Keys.F24 => key.ToString(),
            _ => KeyNames.GetValueOrDefault(key),
        };

        public override string ToString()
        {
            var modifiers = Modifiers;
            return string.Join("+", ModifierNames.Where(m => modifiers.HasFlag(m.Key)).Select(m => m.Name).Append(NameOf(Key) ?? Key.ToString()));
        }

        /// <summary>
        /// A global shortcut takes the keys away from every other program, so
        /// combinations that programs commonly use themselves are refused:
        /// Ctrl+C, Ctrl+Shift+T, Alt+F4 and so on.
        /// </summary>
        public HotkeyProblem Check(Func<HotkeyCombo, bool>? typesCharacter = null)
        {
            if (NameOf(Key) is null) return HotkeyProblem.NotAllowed;
            bool ctrl = Modifiers.HasFlag(Keys.Control), alt = Modifiers.HasFlag(Keys.Alt), shift = Modifiers.HasFlag(Keys.Shift);

            if (Key is Keys.Pause or Keys.Scroll or (>= Keys.F13 and <= Keys.F24)) return HotkeyProblem.None;
            if (Key is >= Keys.F1 and <= Keys.F12)
            {
                bool closesWindows = Key == Keys.F4 && !(ctrl && alt);
                return (ctrl || alt) && !closesWindows ? HotkeyProblem.None : HotkeyProblem.NotAllowed;
            }
            if (!alt || !(ctrl || shift)) return HotkeyProblem.NotAllowed;
            return ctrl && (typesCharacter ?? KeyboardTypesCharacter)(this) ? HotkeyProblem.TypesCharacter : HotkeyProblem.None;
        }

        /// <summary>
        /// Ctrl+Alt is AltGr: on a Turkish keyboard Ctrl+Alt+Q types "@". True
        /// when one of the installed keyboard layouts uses the combination.
        /// </summary>
        private static bool KeyboardTypesCharacter(HotkeyCombo combo)
        {
            var state = new byte[256];
            state[(int)Keys.ControlKey] = state[(int)Keys.LControlKey] = 0x80;
            state[(int)Keys.Menu] = state[(int)Keys.RMenu] = 0x80;
            if (combo.Modifiers.HasFlag(Keys.Shift)) state[(int)Keys.ShiftKey] = state[(int)Keys.LShiftKey] = 0x80;

            var layouts = new IntPtr[32];
            int count = GetKeyboardLayoutList(layouts.Length, layouts);
            foreach (var layout in layouts.Take(count))
            {
                var typed = new StringBuilder(8);
                const uint KeepKeyboardState = 4;
                int length = ToUnicodeEx((uint)combo.Key, MapVirtualKeyEx((uint)combo.Key, 0, layout), state, typed, typed.Capacity, KeepKeyboardState, layout);
                // Negative: a dead key, such as an accent. Control characters are not text.
                if (length < 0 || (length > 0 && !char.IsControl(typed[0]))) return true;
            }
            return false;
        }

        [DllImport("user32.dll")]
        private static extern int GetKeyboardLayoutList(int count, IntPtr[] layouts);

        [DllImport("user32.dll")]
        private static extern uint MapVirtualKeyEx(uint code, uint mapType, IntPtr layout);

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern int ToUnicodeEx(uint key, uint scanCode, byte[] state, StringBuilder text, int size, uint flags, IntPtr layout);
    }

    /// <summary>One system-wide keyboard shortcut. Use on the UI thread.</summary>
    internal sealed class GlobalHotkey : NativeWindow, IDisposable
    {
        private const int WM_HOTKEY = 0x0312;
        private const int Id = 1, ProbeId = 2;
        private const uint MOD_ALT = 1, MOD_CONTROL = 2, MOD_SHIFT = 4, MOD_NOREPEAT = 0x4000;
        private static readonly IntPtr HWND_MESSAGE = new(-3);

        public event Action? Pressed;

        /// <summary>The shortcut that works now; null when off or taken by another program.</summary>
        public HotkeyCombo? Active { get; private set; }

        public GlobalHotkey() => CreateHandle(new CreateParams { Parent = HWND_MESSAGE });

        /// <returns>False when another program already uses the shortcut.</returns>
        public bool Set(HotkeyCombo? combo)
        {
            if (combo == Active) return true;
            if (Active != null) UnregisterHotKey(Handle, Id);
            Active = null;
            if (combo is not HotkeyCombo c) return true;
            if (!Register(Id, c)) return false;
            Active = c;
            return true;
        }

        /// <summary>True when the shortcut is ours already or no other program has it.</summary>
        public bool IsAvailable(HotkeyCombo combo)
        {
            if (combo == Active) return true;
            if (!Register(ProbeId, combo)) return false;
            UnregisterHotKey(Handle, ProbeId);
            return true;
        }

        private bool Register(int id, HotkeyCombo combo)
        {
            uint modifiers = MOD_NOREPEAT;
            if (combo.Modifiers.HasFlag(Keys.Alt)) modifiers |= MOD_ALT;
            if (combo.Modifiers.HasFlag(Keys.Control)) modifiers |= MOD_CONTROL;
            if (combo.Modifiers.HasFlag(Keys.Shift)) modifiers |= MOD_SHIFT;
            return RegisterHotKey(Handle, id, modifiers, (uint)combo.Key);
        }

        protected override void WndProc(ref Message m)
        {
            if (m.Msg == WM_HOTKEY && m.WParam == Id) Pressed?.Invoke();
            base.WndProc(ref m);
        }

        public void Dispose()
        {
            if (Handle == IntPtr.Zero) return;
            Set(null);
            DestroyHandle();
        }

        [DllImport("user32.dll", SetLastError = true)]
        private static extern bool RegisterHotKey(IntPtr hwnd, int id, uint modifiers, uint key);

        [DllImport("user32.dll")]
        private static extern bool UnregisterHotKey(IntPtr hwnd, int id);
    }
}

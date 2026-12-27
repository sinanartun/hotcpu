# Store screenshot tools

These tools made the screenshots in `store/screenshots-1.0.11`.

- The windows and widgets were drawn by `harness/`, a small program around the C# HotCPU. It is in git before the commit that removed the C# code. For the Rust HotCPU, `rust/ui/examples/widget_sheet.rs` draws the widgets.
- `win.ps1` lists and captures a process's windows. `grab.ps1` copies an area of the screen. Both were used for the benchmark window.
- `compose.py` places the captures on 1920x1080 backgrounds with captions. Run it as `python compose.py <root>`, where `<root>` holds `out/`. The result goes to `<root>/store/`.

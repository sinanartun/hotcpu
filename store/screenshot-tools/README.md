# Store screenshot tools

These tools made the screenshots in `store/screenshots-1.0.11`.

- `harness/` is a small WinForms app. It loads a built `HotCPU.dll` and renders screens offscreen with live sensor data:
  - every Settings tab, using PrintWindow
  - every widget style, using DrawToBitmap

  The assembly is named `HotCPU.Tests` so it can reach HotCPU's internal classes. Run it as administrator so the CPU sensors read.

  ```
  dotnet build harness -c Release -p:HotCpuBuildDir=<folder with HotCPU.dll>
  HotCPU.Tests.exe <outDir> <settings.json copy> [widgets]
  ```

  With the third argument it renders only the widgets.

- `win.ps1` lists and captures a process's windows. `grab.ps1` copies an area of the screen. Both were used for the benchmark window.
- `compose.py` places the captures on 1920x1080 backgrounds with captions. Run it as `python compose.py <root>`, where `<root>` holds `out/`. The result goes to `<root>/store/`.

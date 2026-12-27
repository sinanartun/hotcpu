# Project Structure

```
HotCPU/
├── rust/                # The program, see rust/README.md
│   ├── app/             # HotCPU.exe: start, tray, timers, puts the parts together
│   ├── core/            # Settings, texts, alerts, logs, costs, updates, driver setup, sensor readings
│   ├── ui/              # Windows and widgets (Win32, Direct2D, DirectWrite)
│   ├── sensors/         # hotcpu-sensors.exe, reads the hardware (MPL-2.0)
│   ├── licenses/        # License texts that some libraries do not bring
│   └── package.ps1      # Builds the Store package
├── benchmark/           # hotcpu-benchmark.exe (egui)
├── Resources/           # Texts in 29 languages (.resx), built into both programs
├── Images/              # App icons, store logos, screenshots
├── HotCPU.Package/      # Manifest and pictures of the package
├── leaderboard-worker/  # Leaderboard and error reports (Cloudflare Worker)
├── store/               # Store texts, screenshots, trailers
└── website/             # Static product website (Vite)
```

## Architecture Notes
- HotCPU.exe starts hotcpu-sensors.exe twice (graphics cards, everything else) and asks with a line on stdin; the answer is one line of JSON
- Settings are JSON in `%AppData%/HotCPU/settings.json`. Field names and sensor identifiers must stay, because existing files use them
- `core` has no windows and is tested on Linux too

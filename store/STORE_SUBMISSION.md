# HotCPU 1.16 (paket 1.16.0.0) – Microsoft Store gönderimi

Yükleme dosyası: `rust\target\package\HotCPU_1.16.0.0_x64.msixupload` (yaklaşık 12 MB)
Yeniden derlemek için: `rust\package.ps1` (benchmark'ı da derler; Rust ve Windows SDK kurulu olmalıdır)
Uygulama sürümü 1.16, paket sürümü 1.16.0.0. Paket sürümü `rust/app/Cargo.toml` dosyasından gelir. Yeni sürümlerde hem uygulamanın hem benchmark’ın Cargo.toml ve Cargo.lock dosyalarını güncelleyin. Sensör kodu değişirse `rust/package.ps1` içindeki kaynak bağlantısını da o kodu içeren herkese açık GitHub commit’ine güncelleyin.

Paket kimliği, Partner Center'da zaten ayrılmış olan uygulamayla eşleşiyor:
`Name=47566synan.hotcpu`, `Publisher=CN=23A51628-79CC-43CA-89E6-46CBEB43305F`, `Version=1.16.0.0`.
Mağaza paketi Microsoft tarafından imzalanır, bu yüzden `.pfx` anahtarına gerek yoktur.

---

## Partner Center adımları

1. https://partner.microsoft.com/dashboard/apps-and-games/overview adresine girin ve **hotcpu** uygulamasını açın.
2. **Start update** (Güncellemeyi başlat) ile yeni bir gönderim açın.
3. **Packages** bölümüne `HotCPU_1.16.0.0_x64.msixupload` dosyasını sürükleyin. Eski paketi kaldırın. Doğrulamanın yeşil olmasını bekleyin.
4. **Store listings** bölümünde her iki İngilizce kayıt için aşağıdaki açıklamayı ve sürüm notlarını kullanın. Türkçe dahil diğer 28 dilin metinlerini `store/listings/store-listings.json` dosyasından alın.
5. **Properties** bölümünde **Privacy policy URL** alanının dolu olduğunu kontrol edin (aşağıya bakın; Win32 uygulamalarında zorunludur).
6. **Submission options** > **Notes for certification** alanına aşağıdaki sertifikasyon notunu yapıştırın.
7. **Submit to the Store** ile gönderin. Sertifikasyon genellikle 1 ila 3 iş günü sürer.

---

## Fragman müziği (ekip notu)

Türkçe ve İngilizce fragmanlar için [müzik lisansı ve kaynak bilgisi](trailer/licenses/README.md) aynı klasörde arşivlendi. “Pitbull” için atıf isteğe bağlıdır. Parçayı içermeyen sürümlerin mağaza açıklamasına bu adı eklemeyin.

---

## Store açıklaması (English – Description)

> Optional dependency: on AMD Ryzen and some Intel CPUs, reading the CPU temperature requires the free, third-party PawnIO driver (https://github.com/namazso/PawnIO.Setup). HotCPU works without it, and only installs it if you choose to.

HotCPU is a lightweight system tray app that shows your CPU temperature right in the notification area, with optional GPU readings.

Features
- Live CPU temperature in the system tray, colored by your own warning and critical thresholds
- Desktop widgets for CPU, GPU, RAM, disk, network and session electricity cost, in several styles and themes
- Built-in 30-second multi-core CPU benchmark, scored in Apollo Moon Computers (1 point = 1 Apollo Guidance Computer)
- Optional public leaderboard: a score is uploaded only when you choose to publish it, with or without your hardware details
- Light and dark theme that follows Windows
- Start with Windows (optional)
- Available in 29 languages

HotCPU is written in Rust. It checks the Microsoft Store for updates once a day unless you turn off automatic checks. You can also check manually. HotCPU downloads the optional PawnIO driver only with your permission. You decide whether to publish a benchmark score and which optional hardware details to include.

Error reports are off by default. If you enable them, HotCPU removes file paths and your Windows user name before sending reports to the developer.

---

## Store açıklaması (Türkçe – Açıklama)

Türkçe açıklama için `store/listings/store-listings.json` dosyasındaki `tr.description` alanını kullanın.

---

## What's new in this version (English)

- HotCPU now runs on Rust. The download is smaller and the app uses less memory. Your settings and widget positions carry over.
- You can navigate Settings and menus with the keyboard or a screen reader.
- Choose a currency in the cost widget to get a suggested electricity rate. You can edit it.
- The benchmark now starts without the Visual C++ redistributable. We also fixed GPU selection, the cost bar and saving settings while the file is in use.

## Bu sürümde yenilikler (Türkçe)

- HotCPU artık Rust ile çalışıyor. İndirme boyutu küçüldü, bellek kullanımı azaldı. Ayarlarınız ve widget konumlarınız korunuyor.
- Ayarlarda ve menülerde klavyeyle veya ekran okuyucuyla gezinebilirsiniz.
- Maliyet widget’ında para birimi seçtiğinizde HotCPU bir elektrik birim fiyatı öneriyor. Bu fiyatı değiştirebilirsiniz.
- Performans testi artık Visual C++ çalışma zamanı paketi olmadan da açılıyor. Ekran kartı seçimi, maliyet çubuğu ve dosya kullanımdayken ayarların kaydedilmesiyle ilgili hatalar giderildi.

---

## Notes for certification (Partner Center'a yapıştırın)

HotCPU is a Win32 (Desktop Bridge) tray app that reads hardware sensors with its own code. From 1.16 it is written in Rust instead of C#; what it does, its settings and its network use are the same as in 1.15.

Dependency disclosure (policy 10.2.4): on AMD Ryzen and some Intel CPUs, CPU temperature can only be read through the third-party PawnIO kernel driver (https://github.com/namazso/PawnIO.Setup). The driver is NOT bundled in the package. The app works without it (it shows GPU and other sensors, and "--" for CPU). From 1.13 a single window, "Set up CPU temperature", explains the driver and offers Install and Not now. It opens by itself once, on the first start by hand that finds no driver, and afterwards only from the tray menu, the notification about the missing sensor, the CPU widget or Settings. Nothing is downloaded before the user clicks Install. The app then restarts itself as Administrator, with one Windows UAC prompt, downloads the official signed installer from the PawnIO GitHub release, verifies its SHA-256 and Authenticode signature, runs it and shows the result in the same window. If the user refuses the UAC prompt, nothing is downloaded or installed. PawnIO is installed in its default (restricted) mode, which only allows Administrator processes, so on later starts by hand the app asks to run as Administrator; it never prompts at sign-in, and it stops prompting at startup once the user declines. The dependency is disclosed at the beginning of the Store description.

How to test: on a PC without PawnIO, the setup window opens after the first start; choose Not now to use the app without the driver. Right-click the tray icon to open Settings, the desktop widgets and the CPU benchmark. No account or sign-in is required.

Background process: HotCPU starts a windowless program from its package (sensors\hotcpu-sensors.exe) twice, once for the graphics cards and once for the other sensors, so that a crash inside a driver library does not close the app. Both end together with HotCPU. If HotCPU crashes after running for more than a minute, they first start it again; they never do so after the user closed it.

Network use: the benchmark sends a score to https://hotcpu.github.rocks only when the user clicks Publish or Upload Result. From 1.13 the user can add hardware details (motherboard, memory, the disk Windows is installed on, graphics card, monitor, mouse and keyboard model names) to the score. They are listed on screen before the upload and can be unticked; serial numbers are not sent. The privacy policy lists every field that is sent. From 1.13 the app also asks the Store once a day, through Windows.Services.Store, whether an update is available. If so, a small window offers to open the Store page of HotCPU, once per version. The check can be turned off in Settings > General. From 1.15, a Check now button there asks the Store when the user clicks it. From 1.15, HotCPU can also send errors it catches to https://hotcpu.github.rocks, only if the user allows it: it asks once after an error, the default is off, and Settings > General turns it on or off. File paths and the user name are removed first.

---

## Gizlilik politikası (Privacy policy)

Store politikası 10.5.1, Win32 (Desktop Bridge) uygulamaları için her zaman bir gizlilik politikası URL'si ister. Partner Center'da URL zaten doluysa ona dokunmayın. Yoksa `https://hotcpu.github.rocks/privacy.html` adresini girin (kaynağı: `website/privacy.html`). Gönderilen alanların tam listesi o sayfadadır.

Partner Center'daki veri toplama sorularını da buna göre yanıtlayın: kullanıcı bir benchmark puanı yayınlarsa görünen ad, puan, işlemci ve bellek bilgisi, en yüksek sıcaklık ve güç, uygulama sürümü ve donanımdan türetilen bir SHA-256 kimliği gönderilir. 1.13 sürümünden itibaren kullanıcı isterse anakart, bellek, Windows'un kurulu olduğu disk, ekran kartı, monitör, fare ve klavye modelleri de gönderilir. Görünen ad, sonuç ve bu donanım bilgileri herkese açıktır. 1.15 sürümünden itibaren kullanıcı izin verirse yakalanan hatalar da gönderilir (hata metni, işlev adları, HotCPU ve Windows sürümü, 1.15'te .NET sürümü, 1.16'da Rust bilgisi); bunlar herkese açık değildir ve kullanıcıya ya da bilgisayara bağlanmaz.

---

## Bilinen risk: PawnIO sürücüsü

Store politikası 10.2.4'e göre Microsoft dışı sürücülere bağımlılık "genellikle izin verilmez", ancak WHCP sertifikalı sürücüler için duruma göre değerlendirilir. Bu yüzden sertifikasyon bu maddeden reddedebilir. Reddedilirse en basit çözüm, Store sürümünde otomatik indirme/kurma yerine yalnızca PawnIO sayfasını açan bir bağlantı bırakmaktır (kurulum penceresinde, zaten var).

# HotCPU 1.13 (paket 1.13.0.0) – Microsoft Store gönderimi

Yükleme dosyası: `HotCPU.Package\AppPackages\hotcpuPublish_1.13.0.0_x64_bundle.msixupload` (yaklaşık 85 MB)
Yeniden derlemek için: `.\publish_store.ps1` (önce Rust benchmark'ını da derler; Rust kurulu olmalıdır)
Sürüm adı kısa yazılır (1.13, düzeltme için 1.13.1). Paket ise dört sayı ister ve Store son sayının 0 olmasını şart koşar, bu yüzden paket sürümü 1.13.0.0 olur. Uygulama, web sitesi ve sıralama tablosu 1.13 gösterir.
Derlemeden önce sürümü `HotCPU.csproj`, `HotCPU.Package\Package.appxmanifest`, `benchmark\Cargo.toml` ve `benchmark\Cargo.lock` içinde yükseltin.

Paket kimliği, Partner Center'da zaten ayrılmış olan uygulamayla eşleşiyor:
`Name=47566synan.hotcpu`, `Publisher=CN=23A51628-79CC-43CA-89E6-46CBEB43305F`, `Version=1.13.0.0`.
Mağaza paketi Microsoft tarafından imzalanır, bu yüzden `.pfx` anahtarına gerek yoktur.

---

## Partner Center adımları

1. https://partner.microsoft.com/dashboard/apps-and-games/overview adresine girin ve **hotcpu** uygulamasını açın.
2. **Start update** (Güncellemeyi başlat) ile yeni bir gönderim açın.
3. **Packages** bölümüne `hotcpuPublish_1.13.0.0_x64_bundle.msixupload` dosyasını sürükleyin. Eski paketi kaldırın. Doğrulamanın yeşil olmasını bekleyin.
4. **Store listings** > English (ve Türkçe varsa) bölümünde aşağıdaki **Açıklama** ve **What's new** metinlerini yapıştırın.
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
- Desktop widgets for CPU, GPU, RAM, network and session electricity cost, in several styles and themes
- Built-in 30-second multi-core CPU benchmark, scored in Apollo Moon Computers (1 point = 1 Apollo Guidance Computer)
- Optional public leaderboard: a score is uploaded only when you choose to publish it, with or without your hardware details
- Light and dark theme that follows Windows
- Start with Windows (optional)
- Available in 29 languages

Partner Center'daki İngilizce açıklamalarda (iki İngilizce liste) "The app only goes online when..." cümlesini 1.13 ile şununla değiştirin:

> The app only goes online when you choose to install the PawnIO driver or to upload a benchmark score to the leaderboard, and once a day to look for a new version in the Microsoft Store. You can turn that check off.

Diğer 28 dildeki cümle `store/listings/store-listings.json` içinde düzeltildi; Partner Center'a yeniden aktarılması gerekir.

## Store açıklaması (Türkçe – Açıklama)

> İsteğe bağlı bağımlılık: AMD Ryzen ve bazı Intel işlemcilerde CPU sıcaklığını okumak için ücretsiz, üçüncü taraf PawnIO sürücüsü gerekir (https://github.com/namazso/PawnIO.Setup). HotCPU onsuz da çalışır ve sürücüyü yalnızca siz seçerseniz kurar.

HotCPU, CPU sıcaklığınızı doğrudan bildirim alanında gösteren hafif bir sistem tepsisi uygulamasıdır. İsterseniz GPU sıcaklığını da gösterir.

Özellikler
- Sistem tepsisinde canlı CPU sıcaklığı, kendi uyarı ve kritik eşiklerinize göre renklenir
- CPU, GPU, RAM, ağ ve oturum elektrik maliyeti için farklı stil ve temalarda masaüstü widget'ları
- Apollo Ay Bilgisayarı cinsinden puanlanan, 30 saniyelik çok çekirdekli dahili CPU benchmark'ı (1 puan = 1 Apollo bilgisayarı)
- İsteğe bağlı herkese açık sıralama: puan yalnızca siz yayınlamayı seçerseniz, donanım bilgilerinizle veya onlarsız gönderilir
- Windows'a uyan açık ve koyu tema
- Windows ile başlatma (isteğe bağlı)
- 29 dil desteği

---

## What's new in this version (English)

- A crash inside a graphics driver, for example while the driver is being updated, no longer closes HotCPU. GPU readings come back on their own
- If a sensor has to be skipped because it keeps crashing, HotCPU now tells you, and you can try it again from the tray menu
- The benchmark is now one 30-second multi-core test. Scores from the older 4-stage test cannot be compared with it
- Every benchmark run is saved as soon as it finishes, with its own peak temperature and power
- Fixed: Settings could fail to open when the temperature thresholds were set close to 99 °C
- The session cost widget supports 31 currencies
- 17 new languages: Bengali, Czech, Dutch, Indonesian, Italian, Marathi, Persian, Polish, Punjabi, Swahili, Swedish, Tamil, Telugu, Traditional Chinese, Ukrainian, Urdu and Vietnamese. Widgets, menus and the benchmark are now translated too, and Arabic, Persian and Urdu read from right to left. The benchmark race window stays in English for Bengali, Hindi, Marathi, Punjabi, Tamil and Telugu

## Bu sürümde yenilikler (Türkçe)

- Ekran kartı sürücüsünün içindeki bir çökme (örneğin sürücü güncellenirken) artık HotCPU'yu kapatmıyor. GPU değerleri kendiliğinden geri geliyor
- Sürekli çöktüğü için atlanan bir sensör olursa HotCPU bunu bildiriyor; tepsi menüsünden yeniden deneyebilirsiniz
- Benchmark artık 30 saniyelik tek bir çok çekirdekli test. Eski 4 aşamalı testin puanları bununla karşılaştırılamaz
- Her benchmark sonucu, test biter bitmez kendi en yüksek sıcaklık ve güç değeriyle kaydediliyor
- Düzeltildi: sıcaklık eşikleri 99 °C'ye yakın ayarlandığında Ayarlar açılmayabiliyordu
- Oturum maliyeti widget'ı 31 para birimini destekliyor
- 17 yeni dil: Bengalce, Çekçe, Endonezce, Farsça, Felemenkçe, Geleneksel Çince, İsveççe, İtalyanca, Lehçe, Marathi, Pencapça, Svahili, Tamilce, Telugu, Ukraynaca, Urduca ve Vietnamca. Widget'lar, menüler ve benchmark da artık çevrildi; Arapça, Farsça ve Urduca sağdan sola gösteriliyor. Benchmark yarış penceresi Bengalce, Hintçe, Marathi, Pencapça, Tamilce ve Telugu için İngilizce kalıyor

---

## Notes for certification (Partner Center'a yapıştırın)

HotCPU is a Win32 (Desktop Bridge) tray app that reads hardware sensors through LibreHardwareMonitorLib.

Dependency disclosure (policy 10.2.4): on AMD Ryzen and some Intel CPUs, CPU temperature can only be read through the third-party PawnIO kernel driver (https://github.com/namazso/PawnIO.Setup). The driver is NOT bundled in the package. The app works without it (it shows GPU and other sensors, and "--" for CPU). From 1.13 a single window, "Set up CPU temperature", explains the driver and offers Install and Not now. It opens by itself once, on the first start by hand that finds no driver, and afterwards only from the tray menu, the notification about the missing sensor, the CPU widget or Settings. Nothing is downloaded before the user clicks Install. The app then restarts itself as Administrator, with one Windows UAC prompt, downloads the official signed installer from the PawnIO GitHub release, verifies its SHA-256 and Authenticode signature, runs it and shows the result in the same window. If the user refuses the UAC prompt, nothing is downloaded or installed. PawnIO is installed in its default (restricted) mode, which only allows Administrator processes, so on later starts by hand the app asks to run as Administrator; it never prompts at sign-in, and it stops prompting at startup once the user declines. The dependency is disclosed at the beginning of the Store description.

How to test: on a PC without PawnIO, the setup window opens after the first start; choose Not now to use the app without the driver. Right-click the tray icon to open Settings, the desktop widgets and the CPU benchmark. No account or sign-in is required.

Background process: HotCPU starts a second, windowless copy of itself (HotCPU.exe --gpu-worker) that reads the graphics card sensors, so that a crash inside a graphics driver library does not close the app. It ends together with HotCPU.

Network use: the benchmark sends a score to https://hotcpu.github.rocks only when the user clicks Publish or Upload Result. From 1.13 the user can add hardware details (motherboard, memory, the disk Windows is installed on, graphics card, monitor, mouse and keyboard model names) to the score. They are listed on screen before the upload and can be unticked; serial numbers are not sent. The privacy policy lists every field that is sent. From 1.13 the app also asks the Store once a day, through Windows.Services.Store, whether an update is available. If so, a small window offers to open the Store page of HotCPU, once per version. The check can be turned off in Settings > General.

---

## Gizlilik politikası (Privacy policy)

Store politikası 10.5.1, Win32 (Desktop Bridge) uygulamaları için her zaman bir gizlilik politikası URL'si ister. Partner Center'da URL zaten doluysa ona dokunmayın. Yoksa `https://hotcpu.github.rocks/privacy.html` adresini girin (kaynağı: `website/privacy.html`). Gönderilen alanların tam listesi o sayfadadır.

Partner Center'daki veri toplama sorularını da buna göre yanıtlayın: kullanıcı bir benchmark puanı yayınlarsa görünen ad, puan, işlemci ve bellek bilgisi, en yüksek sıcaklık ve güç, uygulama sürümü ve donanımdan türetilen bir SHA-256 kimliği gönderilir. 1.13 sürümünden itibaren kullanıcı isterse anakart, bellek, Windows'un kurulu olduğu disk, ekran kartı, monitör, fare ve klavye modelleri de gönderilir. Görünen ad, sonuç ve bu donanım bilgileri herkese açıktır.

---

## Bilinen risk: PawnIO sürücüsü

Store politikası 10.2.4'e göre Microsoft dışı sürücülere bağımlılık "genellikle izin verilmez", ancak WHCP sertifikalı sürücüler için duruma göre değerlendirilir. Bu yüzden sertifikasyon bu maddeden reddedebilir. Reddedilirse en basit çözüm, Store sürümünde otomatik indirme/kurma yerine yalnızca PawnIO sayfasını açan bir bağlantı bırakmaktır (kurulum penceresinde, `DriverSetupForm.OpenDownloadPage()`, zaten var).

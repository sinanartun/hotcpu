# HotCPU 1.0.10.0 – Microsoft Store gönderimi

Yükleme dosyası: `HotCPU.Package\AppPackages\hotcpuPublish_1.0.10.0_x64_bundle.msixupload` (yaklaşık 85 MB)
Yeniden derlemek için: `.\publish_store.ps1`

Paket kimliği, Partner Center'da zaten ayrılmış olan uygulamayla eşleşiyor:
`Name=47566synan.hotcpu`, `Publisher=CN=23A51628-79CC-43CA-89E6-46CBEB43305F`, `Version=1.0.10.0`.
Mağaza paketi Microsoft tarafından imzalanır, bu yüzden `.pfx` anahtarına gerek yoktur.

---

## Partner Center adımları

1. https://partner.microsoft.com/dashboard/apps-and-games/overview adresine girin ve **hotcpu** uygulamasını açın.
2. **Start update** (Güncellemeyi başlat) ile yeni bir gönderim açın.
3. **Packages** bölümüne `hotcpuPublish_1.0.10.0_x64_bundle.msixupload` dosyasını sürükleyin. Eski 1.0.9.0 paketini kaldırın. Doğrulamanın yeşil olmasını bekleyin.
4. **Store listings** > English (ve Türkçe varsa) bölümünde aşağıdaki **Açıklama** ve **What's new** metinlerini yapıştırın.
5. **Properties** bölümünde **Privacy policy URL** alanının dolu olduğunu kontrol edin (aşağıya bakın; Win32 uygulamalarında zorunludur).
6. **Submission options** > **Notes for certification** alanına aşağıdaki sertifikasyon notunu yapıştırın.
7. **Submit to the Store** ile gönderin. Sertifikasyon genellikle 1 ila 3 iş günü sürer.

---

## Fragman müziği (ekip notu)

Türkçe ve İngilizce fragmanlar için [müzik lisansı ve kaynak bilgisi](trailer/licenses/README.md) aynı klasörde arşivlendi. “Pitbull” için atıf isteğe bağlıdır. Parçayı içermeyen sürümlerin mağaza açıklamasına bu adı eklemeyin.

---

## Store açıklaması (English – Description)

> Optional dependency: on AMD Ryzen and some Intel CPUs, reading the CPU temperature requires the free, third-party PawnIO driver (https://github.com/namazso/PawnIO.Setup). HotCPU works without it, and only installs it if you choose to from the tray menu.

HotCPU is a lightweight system tray app that shows your CPU temperature right in the notification area, with optional GPU readings.

Features
- Live CPU temperature in the system tray, colored by your own warning and critical thresholds
- Hover window with CPU, GPU and per-sensor details
- Built-in multi-threaded CPU benchmark, scored against a Raspberry Pi 5
- Light and dark theme that follows Windows
- Start with Windows (optional)
- Available in 12 languages

## Store açıklaması (Türkçe – Açıklama)

> İsteğe bağlı bağımlılık: AMD Ryzen ve bazı Intel işlemcilerde CPU sıcaklığını okumak için ücretsiz, üçüncü taraf PawnIO sürücüsü gerekir (https://github.com/namazso/PawnIO.Setup). HotCPU onsuz da çalışır ve sürücüyü yalnızca siz tepsi menüsünden seçerseniz kurar.

HotCPU, CPU sıcaklığınızı doğrudan bildirim alanında gösteren hafif bir sistem tepsisi uygulamasıdır. İsterseniz GPU sıcaklığını da gösterir.

Özellikler
- Sistem tepsisinde canlı CPU sıcaklığı, kendi uyarı ve kritik eşiklerinize göre renklenir
- CPU, GPU ve sensör ayrıntılarını gösteren üzerine gelme penceresi
- Raspberry Pi 5'e göre puanlanan, çok çekirdekli dahili CPU benchmark'ı
- Windows'a uyan açık ve koyu tema
- Windows ile başlatma (isteğe bağlı)
- 12 dil desteği

---

## What's new in this version (English)

- Fixed crashes on some NVIDIA and AMD graphics drivers. If a graphics driver still crashes, HotCPU now skips that device on the next start instead of crashing again
- Faster startup: hardware is detected in the background, so Windows no longer reports HotCPU as not responding
- Settings and the sensor window now scale correctly on high-resolution (150%/200%) screens, and Save is always visible
- CPU temperature is no longer guessed from other sensors; it shows "--" until a real CPU sensor is available
- New CPU benchmark tab: a multi-threaded ray-tracing test scored relative to a Raspberry Pi 5
- Ryzen and Intel temperatures are read through the optional PawnIO driver, which HotCPU can download and install for you after verifying its checksum and digital signature. PawnIO only allows Administrator access, so HotCPU offers to restart as Administrator to read the CPU temperature; if you decline, it won't ask again at startup
- Translation updates for all 12 languages

## Bu sürümde yenilikler (Türkçe)

- Bazı NVIDIA ve AMD ekran kartı sürücülerindeki çökmeler düzeltildi. Bir sürücü yine çökerse HotCPU bir sonraki açılışta o cihazı atlıyor, tekrar tekrar çökmüyor
- Daha hızlı açılış: donanım arka planda algılanıyor, Windows artık HotCPU'yu "yanıt vermiyor" olarak göstermiyor
- Ayarlar ve sensör penceresi yüksek çözünürlüklü (%150/%200) ekranlarda doğru ölçekleniyor, Kaydet düğmesi her zaman görünüyor
- CPU sıcaklığı artık başka sensörlerden tahmin edilmiyor; gerçek CPU sensörü yoksa "--" gösteriliyor
- Yeni CPU benchmark sekmesi: Raspberry Pi 5'e göre puanlanan çok çekirdekli ışın izleme testi
- Ryzen ve Intel sıcaklıkları isteğe bağlı PawnIO sürücüsüyle okunuyor; HotCPU sürücüyü sağlama toplamını ve dijital imzasını doğruladıktan sonra indirip kurabiliyor. PawnIO yalnızca yönetici erişimine izin verdiği için HotCPU, CPU sıcaklığını okumak üzere yönetici olarak yeniden başlatmayı öneriyor; reddederseniz açılışta tekrar sormuyor
- 12 dilin tamamında çeviri güncellemeleri

---

## Notes for certification (Partner Center'a yapıştırın)

HotCPU is a Win32 (Desktop Bridge) tray app that reads hardware sensors through LibreHardwareMonitorLib.

Dependency disclosure (policy 10.2.4): on AMD Ryzen and some Intel CPUs, CPU temperature can only be read through the third-party PawnIO kernel driver (https://github.com/namazso/PawnIO.Setup). The driver is NOT bundled in the package. The app works without it (it shows GPU and other sensors, and "--" for CPU). Only when the user explicitly clicks "Install PawnIO driver" in the tray menu does the app download the official signed installer from the PawnIO GitHub release, verify its SHA-256 and Authenticode signature, and launch it with a Windows UAC prompt. PawnIO is installed in its default (restricted) mode, which only allows Administrator processes, so the app offers to restart itself as Administrator; it never prompts at sign-in, and it stops prompting at startup once the user declines. The dependency is disclosed at the beginning of the Store description.

How to test: right-click the tray icon to open Settings, the hover window and the CPU benchmark. No account or sign-in is required.

---

## Gizlilik politikası (Privacy policy)

Store politikası 10.5.1, Win32 (Desktop Bridge) uygulamaları için her zaman bir gizlilik politikası URL'si ister. Partner Center'da URL zaten doluysa ona dokunmayın. Yoksa aşağıdaki metni web sitenizde (ör. `website/` altındaki siteye bir sayfa olarak) yayınlayıp URL'sini girin:

> HotCPU does not collect, store or send any personal information. Temperature readings, settings and logs stay on your PC (in %LOCALAPPDATA%\HotCPU). The app connects to the internet only when you choose to install the PawnIO driver (to download it from GitHub). The benchmark can upload a score only if you set an upload address yourself; nothing is uploaded by default.

---

## Bilinen risk: PawnIO sürücüsü

Store politikası 10.2.4'e göre Microsoft dışı sürücülere bağımlılık "genellikle izin verilmez", ancak WHCP sertifikalı sürücüler için duruma göre değerlendirilir. Bu yüzden sertifikasyon bu maddeden reddedebilir. Reddedilirse en basit çözüm, Store sürümünde otomatik indirme/kurma yerine yalnızca PawnIO sayfasını açan bir bağlantı bırakmaktır (kod tarafında `OpenPawnIoReleases()` zaten var).

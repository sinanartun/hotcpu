"""HotCPU 1.17.0 widget and sensor logging fixes."""

EN = ['The network widget no longer counts Wi-Fi and Ethernet traffic more than once.',
 'CPU, GPU and RAM readings are more accurate. Disk speeds and energy costs now update correctly at longer '
 'refresh intervals.',
 'HotCPU now warns you if it cannot write the sensor log.']

RN = {
    'tr': [
        'Ağ widget’ı artık Wi-Fi ve Ethernet trafiğini birden fazla kez saymıyor.',
        'CPU, GPU ve RAM ölçümleri iyileştirildi. Uzun yenileme aralıklarında disk hızları ve enerji maliyeti artık doğru güncelleniyor.',
        'HotCPU sensör günlüğünü yazamadığında sizi uyarıyor.',
    ],
    'de': [
        'Das Netzwerk-Widget zählt den Datenverkehr über WLAN und Ethernet nicht mehr mehrfach.',
        'Die Messwerte für CPU, GPU und RAM sind genauer. Auch bei längeren Aktualisierungsintervallen werden die Datenträgergeschwindigkeit und die Stromkosten korrekt aktualisiert.',
        'HotCPU warnt Sie, wenn das Sensorprotokoll nicht geschrieben werden kann.',
    ],
    'fr': [
        'Le widget réseau ne compte plus plusieurs fois le trafic Wi-Fi et Ethernet.',
        'Les mesures du processeur, du GPU et de la RAM sont plus précises. Les débits des disques et le coût de l’électricité sont désormais correctement actualisés, même à intervalles longs.',
        'HotCPU vous avertit si l’écriture du journal des capteurs échoue.',
    ],
    'es': [
        'El widget de red ya no cuenta varias veces el tráfico de Wi-Fi y Ethernet.',
        'Las mediciones de CPU, GPU y RAM son más precisas. Las velocidades de disco y el coste de la electricidad se actualizan correctamente incluso con intervalos largos.',
        'HotCPU te avisa si no puede escribir en el registro de sensores.',
    ],
    'it': [
        'Il widget di rete non conteggia più volte il traffico Wi-Fi ed Ethernet.',
        'Le letture di CPU, GPU e RAM sono più precise. Le velocità dei dischi e il costo dell’energia si aggiornano correttamente anche con intervalli lunghi.',
        'HotCPU ti avvisa se non riesce a scrivere nel registro dei sensori.',
    ],
    'pt-br': [
        'O widget de rede não conta mais o tráfego Wi-Fi e Ethernet várias vezes.',
        'As leituras de CPU, GPU e RAM estão mais precisas. As velocidades dos discos e o custo de energia são atualizados corretamente mesmo com intervalos longos.',
        'O HotCPU avisa se não conseguir gravar o registro dos sensores.',
    ],
    'nl': [
        'De netwerkwidget telt wifi- en ethernetverkeer niet meer dubbel.',
        'De metingen van CPU, GPU en RAM zijn nauwkeuriger. Schijfsnelheden en stroomkosten worden ook bij langere intervallen correct bijgewerkt.',
        'HotCPU waarschuwt je als het sensorlogboek niet kan worden geschreven.',
    ],
    'sv': [
        'Nätverkswidgeten räknar inte längre samma wifi- och Ethernettrafik flera gånger.',
        'Mätvärdena för CPU, GPU och RAM är mer exakta. Diskhastigheter och elkostnader uppdateras korrekt även vid längre uppdateringsintervall.',
        'HotCPU varnar dig om det inte går att skriva till sensorloggen.',
    ],
    'pl': [
        'Widżet sieci nie zlicza już wielokrotnie tego samego ruchu Wi-Fi i Ethernet.',
        'Odczyty CPU, GPU i RAM są dokładniejsze. Prędkości dysków i koszty energii są poprawnie aktualizowane także przy dłuższych odstępach odświeżania.',
        'HotCPU ostrzega, gdy nie może zapisać dziennika czujników.',
    ],
    'cs': [
        'Widget sítě už nezapočítává provoz přes Wi-Fi a Ethernet víckrát.',
        'Údaje o CPU, GPU a RAM jsou přesnější. Rychlosti disků a náklady na elektřinu se správně aktualizují i při delších intervalech obnovování.',
        'HotCPU vás upozorní, pokud nemůže zapisovat do protokolu senzorů.',
    ],
    'ru': [
        'Виджет сети больше не учитывает трафик Wi-Fi и Ethernet несколько раз.',
        'Показания ЦП, графического процессора и ОЗУ стали точнее. Скорость дисков и стоимость электроэнергии обновляются корректно даже при больших интервалах обновления.',
        'HotCPU предупреждает, если не удаётся записать данные в журнал датчиков.',
    ],
    'uk': [
        'Віджет мережі більше не враховує трафік Wi-Fi та Ethernet кілька разів.',
        'Показники ЦП, графічного процесора й оперативної пам’яті стали точнішими. Швидкість дисків і вартість електроенергії оновлюються правильно навіть за великих інтервалів оновлення.',
        'HotCPU попереджає, якщо не вдається записати дані в журнал датчиків.',
    ],
    'id': [
        'Widget jaringan tidak lagi menghitung lalu lintas Wi-Fi dan Ethernet lebih dari sekali.',
        'Pembacaan CPU, GPU, dan RAM lebih akurat. Kecepatan disk dan biaya listrik kini diperbarui dengan benar meski interval pembaruan panjang.',
        'HotCPU memberi peringatan jika tidak dapat menulis log sensor.',
    ],
    'vi': [
        'Tiện ích mạng không còn đếm trùng lưu lượng Wi-Fi và Ethernet.',
        'Số liệu CPU, GPU và RAM chính xác hơn. Tốc độ ổ đĩa và chi phí điện được cập nhật chính xác ngay cả khi khoảng thời gian giữa các lần cập nhật dài.',
        'HotCPU sẽ cảnh báo nếu không thể ghi nhật ký cảm biến.',
    ],
    'sw': [
        'Wijeti ya mtandao haihesabu tena data ya Wi-Fi na Ethernet zaidi ya mara moja.',
        'Vipimo vya CPU, GPU na RAM ni sahihi zaidi. Kasi ya diski na gharama ya umeme husasishwa kwa usahihi hata kukiwa na muda mrefu kati ya masasisho.',
        'HotCPU hukuonya ikiwa haiwezi kuandika kumbukumbu za vitambuzi.',
    ],
    'ja': [
        'ネットワークウィジェットが Wi-Fi とイーサネットの通信量を重複して数える問題を修正しました。',
        'CPU、GPU、RAM の測定精度が向上しました。更新間隔が長い場合もディスク速度と電気料金が正しく更新されます。',
        'センサーログを書き込めない場合に HotCPU が警告を表示します。',
    ],
    'ko': [
        '네트워크 위젯에서 Wi-Fi 및 이더넷 트래픽이 중복 집계되던 문제를 해결했습니다.',
        'CPU, GPU, RAM 측정값이 더 정확해졌습니다. 새로 고침 간격이 길어도 디스크 속도와 전기 요금이 올바르게 갱신됩니다.',
        '센서 로그를 기록할 수 없으면 HotCPU에서 경고를 표시합니다.',
    ],
    'zh-hans': [
        '修复了网络小组件重复统计 Wi-Fi 和以太网流量的问题。',
        '提高了 CPU、GPU 和内存读数的准确性。即使刷新间隔较长，磁盘速度和电费也能正确更新。',
        '如果无法写入传感器日志，HotCPU 会发出提醒。',
    ],
    'zh-hant': [
        '修正網路小工具重複計算 Wi-Fi 和乙太網路流量的問題。',
        'CPU、GPU 和記憶體的讀數更準確。即使重新整理間隔較長，磁碟速度和電費也能正確更新。',
        '如果無法寫入感應器記錄，HotCPU 會發出提醒。',
    ],
    'ar': [
        'لم تعد أداة الشبكة تحتسب حركة بيانات Wi-Fi وEthernet أكثر من مرة.',
        'أصبحت قراءات المعالج ومعالج الرسومات وذاكرة RAM أدق. وتُحدَّث سرعات الأقراص وتكلفة الكهرباء بشكل صحيح حتى مع طول الفترات بين التحديثات.',
        'ينبّهك HotCPU إذا تعذّرت الكتابة في سجل المستشعرات.',
    ],
    'fa': [
        'ابزارک شبکه دیگر ترافیک وای\u200cفای و اترنت را چند بار حساب نمی\u200cکند.',
        'اندازه\u200cگیری\u200cهای پردازنده، پردازندهٔ گرافیکی و رم دقیق\u200cتر شده\u200cاند. سرعت دیسک و هزینهٔ برق حتی با فاصلهٔ زیاد بین به\u200cروزرسانی\u200cها به\u200cدرستی به\u200cروز می\u200cشوند.',
        'اگر نوشتن در گزارش حسگرها ممکن نباشد، HotCPU به شما هشدار می\u200cدهد.',
    ],
    'ur': [
        'نیٹ ورک ویجٹ اب Wi-Fi اور ایتھرنیٹ ٹریفک کو ایک سے زیادہ بار شمار نہیں کرتا۔',
        'CPU، GPU اور RAM کی پیمائش زیادہ درست ہو گئی ہے۔ اب طویل وقفوں کے بعد بھی ڈسک کی رفتار اور بجلی کی لاگت درست طور پر اپ ڈیٹ ہوتی ہیں۔',
        'اگر سینسر لاگ میں لکھنا ممکن نہ ہو تو HotCPU آپ کو خبردار کرتا ہے۔',
    ],
    'hi': [
        'नेटवर्क विजेट अब वाई-फ़ाई और ईथरनेट ट्रैफ़िक को एक से ज़्यादा बार नहीं गिनता।',
        'CPU, GPU और RAM के आँकड़े ज़्यादा सटीक हैं। अब लंबे अंतराल पर भी डिस्क की गति और बिजली की लागत सही ढंग से अपडेट होती हैं।',
        'सेंसर लॉग में जानकारी दर्ज न हो पाने पर HotCPU आपको चेतावनी देता है।',
    ],
    'bn': [
        'নেটওয়ার্ক উইজেট এখন আর একই Wi-Fi ও ইথারনেট ট্রাফিক একাধিকবার গণনা করে না।',
        'CPU, GPU ও RAM-এর পরিমাপ আরও নির্ভুল হয়েছে। দীর্ঘ বিরতিতেও ডিস্কের গতি ও বিদ্যুতের খরচ সঠিকভাবে আপডেট হয়।',
        'সেন্সর লগে লিখতে না পারলে HotCPU আপনাকে সতর্ক করে।',
    ],
    'mr': [
        'नेटवर्क विजेट आता वाय-फाय आणि इथरनेटवरील डेटा वाहतूक एकापेक्षा जास्त वेळा मोजत नाही.',
        'CPU, GPU आणि RAM ची मोजमापे अधिक अचूक झाली आहेत. मोठ्या अंतरानेही डिस्कचा वेग आणि विजेचा खर्च आता योग्य प्रकारे अपडेट होतात.',
        'सेन्सर लॉगमध्ये नोंद करता आली नाही तर HotCPU तुम्हाला सूचना देते.',
    ],
    'pa': [
        'ਨੈੱਟਵਰਕ ਵਿਜੈੱਟ ਹੁਣ ਵਾਈ-ਫਾਈ ਅਤੇ ਈਥਰਨੈੱਟ ਟ੍ਰੈਫਿਕ ਨੂੰ ਇੱਕ ਤੋਂ ਵੱਧ ਵਾਰ ਨਹੀਂ ਗਿਣਦਾ।',
        'CPU, GPU ਅਤੇ RAM ਦੇ ਮਾਪ ਹੋਰ ਸਹੀ ਹੋ ਗਏ ਹਨ। ਹੁਣ ਲੰਮੇ ਵਕਫ਼ਿਆਂ ਤੋਂ ਬਾਅਦ ਵੀ ਡਿਸਕ ਦੀ ਗਤੀ ਅਤੇ ਬਿਜਲੀ ਦਾ ਖ਼ਰਚ ਸਹੀ ਤਰ੍ਹਾਂ ਅੱਪਡੇਟ ਹੁੰਦੇ ਹਨ।',
        'ਜੇ ਸੈਂਸਰ ਲੌਗ ਵਿੱਚ ਲਿਖਿਆ ਨਾ ਜਾ ਸਕੇ ਤਾਂ HotCPU ਤੁਹਾਨੂੰ ਚੇਤਾਵਨੀ ਦਿੰਦਾ ਹੈ।',
    ],
    'ta': [
        'நெட்வொர்க் விட்ஜெட் இப்போது வைஃபை மற்றும் ஈதர்நெட் தரவுப் போக்குவரத்தை ஒன்றுக்கு மேற்பட்ட முறை கணக்கிடுவதில்லை.',
        'CPU, GPU மற்றும் RAM அளவீடுகள் மேலும் துல்லியமாகியுள்ளன. நீண்ட இடைவெளிகளிலும் வட்டு வேகமும் மின்சாரச் செலவும் சரியாகப் புதுப்பிக்கப்படுகின்றன.',
        'சென்சார் பதிவில் எழுத முடியாவிட்டால் HotCPU உங்களை எச்சரிக்கும்.',
    ],
    'te': [
        'నెట్\u200cవర్క్ విడ్జెట్ ఇప్పుడు వై-ఫై, ఈథర్\u200cనెట్ ట్రాఫిక్\u200cను ఒకటి కంటే ఎక్కువసార్లు లెక్కించదు.',
        'CPU, GPU, RAM కొలతలు మరింత కచ్చితంగా ఉన్నాయి. ఎక్కువ విరామం తర్వాత కూడా డిస్క్ వేగం, విద్యుత్ ఖర్చు సరిగ్గా నవీకరించబడతాయి.',
        'సెన్సార్ లాగ్\u200cలో రాయలేకపోతే HotCPU మిమ్మల్ని హెచ్చరిస్తుంది.',
    ],
    'hu': [
        'A hálózati widget már nem számolja többször ugyanazt a Wi-Fi- és Ethernet-forgalmat.',
        'Pontosabbak a CPU, a GPU és a RAM mérési adatai. A lemezsebesség és az áramköltség hosszabb frissítési időközök esetén is helyesen frissül.',
        'A HotCPU figyelmeztet, ha nem tud írni az érzékelők naplójába.',
    ],
    'fil': [
        'Hindi na binibilang nang higit sa isang beses ng widget ng network ang trapiko sa Wi-Fi at Ethernet.',
        'Mas tumpak na ang mga sukat ng CPU, GPU at RAM. Tama na ang pag-update ng bilis ng disk at gastos sa kuryente kahit mahaba ang pagitan ng mga pag-update.',
        'Babalaan ka ng HotCPU kapag hindi ito makapagsulat sa log ng mga sensor.',
    ],
    'ro': [
        'Widgetul de rețea nu mai contorizează de mai multe ori traficul Wi-Fi și Ethernet.',
        'Măsurătorile pentru CPU, GPU și RAM sunt mai precise. Vitezele discurilor și costul energiei electrice se actualizează corect și la intervale mai lungi.',
        'HotCPU te avertizează dacă nu poate scrie în jurnalul senzorilor.',
    ],
    'af': [
        'Die netwerklegstuk tel nie meer Wi-Fi- en Ethernetverkeer meer as een keer nie.',
        'Die lesings vir die SVE, GPU en RAM is akkurater. Skyfspoed en elektrisiteitskoste word nou ook met langer tussenposes korrek bygewerk.',
        'HotCPU waarsku jou as dit nie na die sensorlogboek kan skryf nie.',
    ],
    'ms': [
        'Widget rangkaian tidak lagi mengira trafik Wi-Fi dan Ethernet lebih daripada sekali.',
        'Bacaan CPU, GPU dan RAM lebih tepat. Kelajuan cakera dan kos elektrik kini dikemas kini dengan betul walaupun sela masa muat semula panjang.',
        'HotCPU memberi amaran jika tidak dapat menulis log penderia.',
    ],
    'el': [
        'Το γραφικό στοιχείο δικτύου δεν μετρά πλέον την ίδια κίνηση Wi-Fi και Ethernet πολλές φορές.',
        'Οι ενδείξεις CPU, GPU και RAM είναι ακριβέστερες. Οι ταχύτητες των δίσκων και το κόστος ρεύματος ενημερώνονται σωστά ακόμη και με μεγάλα διαστήματα ανανέωσης.',
        'Το HotCPU σάς ειδοποιεί αν δεν μπορεί να γράψει στο αρχείο καταγραφής αισθητήρων.',
    ],
    'fi': [
        'Verkkopienoissovellus ei enää laske samaa Wi-Fi- ja Ethernet-liikennettä moneen kertaan.',
        'Suorittimen, näytönohjaimen ja RAM-muistin mittaustulokset ovat tarkempia. Levyn nopeudet ja sähkökustannukset päivittyvät oikein myös pitkillä päivitysväleillä.',
        'HotCPU varoittaa, jos anturilokiin kirjoittaminen ei onnistu.',
    ],
    'sk': [
        'Sieťový widget už nezapočítava prenosy cez Wi-Fi a Ethernet viackrát.',
        'Údaje o CPU, GPU a RAM sú presnejšie. Rýchlosti diskov a náklady na elektrinu sa správne aktualizujú aj pri dlhších intervaloch obnovovania.',
        'HotCPU vás upozorní, ak sa nedá zapisovať do denníka snímačov.',
    ],
    'hr': [
        'Mrežni widget više ne broji isti promet putem Wi-Fi veze i Etherneta više puta.',
        'Očitanja procesora, grafičkog procesora i RAM-a su preciznija. Brzine diskova i trošak električne energije ispravno se ažuriraju i pri duljim intervalima osvježavanja.',
        'HotCPU vas upozorava ako ne može pisati u zapisnik senzora.',
    ],
    'th': [
        'วิดเจ็ตเครือข่ายไม่นับปริมาณข้อมูล Wi-Fi และอีเทอร์เน็ตซ้ำอีกต่อไป',
        'ค่า CPU, GPU และ RAM แม่นยำขึ้น ความเร็วดิสก์และค่าไฟฟ้าอัปเดตได้ถูกต้องแม้ตั้งช่วงเวลารีเฟรชไว้นาน',
        'HotCPU จะแจ้งเตือนหากเขียนบันทึกเซ็นเซอร์ไม่ได้',
    ],
    'he': [
        'רכיב הרשת כבר לא סופר את אותה תעבורת Wi-Fi ו-Ethernet יותר מפעם אחת.',
        'מדידות המעבד, המעבד הגרפי וזיכרון ה-RAM מדויקות יותר. מהירויות הכוננים ועלויות החשמל מתעדכנות כראוי גם במרווחי רענון ארוכים.',
        'אם לא ניתן לכתוב ביומן החיישנים, תוצג התראה ב-HotCPU.',
    ],
    'bg': [
        'Мрежовата джаджа вече не отчита трафика през Wi-Fi и Ethernet по няколко пъти.',
        'Показанията за процесора, графичния процесор и RAM са по-точни. Скоростите на дисковете и разходите за ток се обновяват правилно и при по-дълги интервали.',
        'HotCPU ви предупреждава, ако не може да пише в дневника на сензорите.',
    ],
    'da': [
        'Netværkswidgetten tæller ikke længere den samme wi-fi- og Ethernet-trafik flere gange.',
        'Målingerne af CPU, GPU og RAM er mere præcise. Diskhastigheder og strømudgifter opdateres korrekt selv ved længere opdateringsintervaller.',
        'HotCPU advarer dig, hvis der ikke kan skrives til sensorloggen.',
    ],
    'be': [
        'Сеткавы віджэт больш не ўлічвае трафік Wi-Fi і Ethernet некалькі разоў.',
        'Паказанні працэсара, графічнага працэсара і аператыўнай памяці сталі дакладнейшымі. Хуткасць дыскаў і кошт электраэнергіі абнаўляюцца правільна нават пры доўгіх інтэрвалах абнаўлення.',
        'HotCPU папярэджвае, калі не ўдаецца запісаць даныя ў журнал датчыкаў.',
    ],
    'nb': [
        'Nettverkswidgeten teller ikke lenger den samme Wi-Fi- og Ethernet-trafikken flere ganger.',
        'Målingene av CPU, GPU og RAM er mer nøyaktige. Diskhastigheter og strømkostnader oppdateres riktig også ved lengre oppdateringsintervaller.',
        'HotCPU varsler deg hvis det ikke er mulig å skrive til sensorloggen.',
    ],
    'sr-latn': [
        'Mrežni vidžet više ne broji isti Wi-Fi i Ethernet saobraćaj više puta.',
        'Očitavanja procesora, grafičkog procesora i RAM-a su preciznija. Brzine diskova i trošak struje ispravno se ažuriraju i pri dužim intervalima osvežavanja.',
        'HotCPU vas upozorava ako ne može da upiše podatke u dnevnik senzora.',
    ],
    'si': [
        'ජාල විජට්ටුව දැන් Wi-Fi සහ ඊතර්නෙට් දත්ත ගමනාගමනය එක් වරකට වඩා ගණන් නොගනී.',
        'CPU, GPU සහ RAM මිනුම් වඩාත් නිවැරදියි. යාවත්කාලීන කිරීම් අතර කාලය දිගු වුවද තැටි වේගය සහ විදුලි පිරිවැය නිවැරදිව යාවත්කාලීන වේ.',
        'සංවේදක ලොගයට ලිවිය නොහැකි විට HotCPU ඔබට අනතුරු අඟවයි.',
    ],
    'lt': [
        'Tinklo valdiklis nebeskaičiuoja to paties „Wi-Fi“ ir eterneto duomenų srauto kelis kartus.',
        'Procesoriaus, vaizdo plokštės ir RAM rodmenys tikslesni. Diskų sparta ir elektros išlaidos teisingai atnaujinamos net ir pasirinkus ilgesnius atnaujinimo intervalus.',
        '„HotCPU“ įspėja, jei nepavyksta įrašyti duomenų į jutiklių žurnalą.',
    ],
    'sl': [
        'Omrežni gradnik ne šteje več prometa prek omrežij Wi-Fi in Ethernet večkrat.',
        'Odčitki procesorja, grafičnega procesorja in pomnilnika RAM so natančnejši. Hitrosti diskov in stroški elektrike se pravilno posodabljajo tudi pri daljših intervalih osveževanja.',
        'HotCPU vas opozori, če ne more pisati v dnevnik tipal.',
    ],
    'kk': [
        'Желі виджеті енді Wi-Fi және Ethernet трафигін бірнеше рет есептемейді.',
        'Процессор, графикалық процессор және жедел жад көрсеткіштері дәлірек болды. Жаңарту аралығы ұзақ болса да, диск жылдамдығы мен электр энергиясының құны дұрыс жаңартылады.',
        'Датчиктер журналына жазу мүмкін болмаса, HotCPU ескертеді.',
    ],
    'lv': [
        'Tīkla logrīks vairs neuzskaita vienu un to pašu Wi-Fi un Ethernet datplūsmu vairākas reizes.',
        'Procesora, grafikas procesora un operatīvās atmiņas rādījumi ir precīzāki. Disku ātrums un elektroenerģijas izmaksas tiek atjauninātas pareizi arī tad, ja atsvaidzināšanas intervāli ir garāki.',
        'HotCPU brīdina, ja neizdodas ierakstīt datus sensoru žurnālā.',
    ],
}

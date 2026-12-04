# Yerel gözlem raporları

Asistan'ın Analiz bölümündeki Raporlar, yüklü kadrodan kondisyon veya kadro
özeti hazırlar. Bunlar Rust'ın yerel hesaplarıdır; bir AI yanıtı veya yeni oyun
okuması olarak gösterilmez. Her raporda kulüp, oyun tarihi ve gözlemin alındığı
zaman bulunur. Bilinmeyen değerler sağlıklı, sıfır veya ortalama kabul edilmez.

Kalıcı kariyer kimliği kanıtlanan kaynaklarda görev 1, 7 veya 30 **oyun günü**
aralığıyla etkinleştirilebilir. Mevcut canlı bağlantıda kariyer kimliği henüz
doğrulanmadığından bu otomatik seçenek kapalıdır; görev kapalı kaydedilip
“Şimdi hazırla” ile mevcut gözlem raporlanabilir. Kimliği doğrulanan kaynakta ilk etkin
kaydetmede mevcut gözlemden bir rapor hazırlanır. Daha sonra yalnız yeni kadro
verisi kabul edildiğinde günü gelen görevler değerlendirilir. Sürekli tarama,
arka plan zamanlayıcısı, kendiliğinden Load Game, AI çağrısı veya oyun verisi
üzerinde değişiklik yoktur. Günler atlandığında geçmiş günlere hayalî raporlar
üretilmez; yalnız gerçek yeni gözlemin tarihi kullanılır.

“Şimdi hazırla” mevcut yüklenmiş gözlemle çalışır. Oyun ilerlediyse güncel rapor
öncesinde Load Game ile yeni gözlemi almak gerekir. Aynı görev ve oyun gününde
tek rapor bulunur; açık istekte yeniden hazırlamak o günün raporunu günceller.
Görev adını/türünü değiştirmek eski raporun etiketini değiştirmez. Görevi silmek
ona ait raporları da siler.

Raporlar yalnız ortak oyuncu gözlemlerini kullanır. CA/PA, gizli özellikler,
native moral birimleri, düzenleme günlükleri, dosya yolları ve bağlantı yetkileri
rapor yapısına girmez. Editörün açılması gerekmez.

Kariyerin kalıcı kimliği henüz doğrulanamadığında görevler yalnız kabul edilmiş
çalışma alanında korunur. Normal yeniden yükleme yeni bir alan oluşturursa eski
görevler otomatik devralınmaz. Aynı alanın kanıtlanan devamında geri tarihli bir
kayıt yüklenirse dönemsel raporlar önceki tarihe yetişene kadar bekler; sonraki
tarihlerde alınmış raporlar gösterilmez. Açık “Şimdi hazırla” isteği geriye
ayarlanmış takvimi sıfırlamaz.

Yerel sınırlar: çalışma alanında 16 görev / son 32 rapor; toplamda 128 görev /
512 rapor. Liste sayfası 10 rapor, ayrıntı en çok 20 oyuncu gösterir ve kalanların
sayısını belirtir. Oluşturma kimlikleri, silinen görevi gecikmiş bir istekle
tekrar oluşturmamak için tutulur; toplam sınır 2048 kimliktir.

Kayıt/güncelleme sürüm kontrolüyle yapılır. Cevabı belirsiz bir işlem yeniden
uygulanmaz: kurtarma adımı eski sürümü kapatıp geçerli kaydı yeniden okur. Yeni
kadro ve ona bağlı otomatik raporlar aynı veritabanı işlemi içinde saklanır;
başarısız kayıtta yarım güncel kadro yayımlanmaz.

Bu geliştirme aşamasında kaynak ve derleme kontrolleri yapıldı. Oyun içinde
açılış, görünüm, günlük akış ve yeniden yükleme denemeleri kullanıcıyla yapılacak;
bu belge bu testlerin geçtiğini söylemez.

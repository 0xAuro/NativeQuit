<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeQuit/refs/heads/main/assets/icon.png" alt="NativeQuit Logosu" width="100">
</p>

<h1 align="center">NativeQuit</h1>

<p align="center">
  Duraklatma Menüsüne <strong>Oyundan çık</strong> düğmesi ekleyen bağımsız <a href="https://github.com/letilav0/VISE">VISE</a> eklentisi: Kaydet ve çık, canlı önizlemeli 20 çıkış arka planı, uyarlanabilir kontrolcü simgeleri ve 13 dil. Tüm seçenekler Duraklatma Menüsünden anında güncellenir.
</p>

---

<div align="center">

[![GitHub Downloads (all assets, all releases)](https://img.shields.io/github/downloads/0xAuro/NativeQuit/total?label=Total%20Downloads&style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases)
[![GitHub Downloads (specific asset, latest release)](https://img.shields.io/github/downloads/0xAuro/NativeQuit/latest/NativeQuit-v0.8.0.zip?displayAssetName=false&style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases/tag/v0.8.0)
[![GitHub Release Date](https://img.shields.io/github/release-date/0xAuro/NativeQuit?style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases/latest)
[![GitHub Release Version](https://img.shields.io/github/v/release/0xAuro/NativeQuit?style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases/latest)

[![Mod size](https://img.shields.io/badge/Mod_Size-378.6_KiB-0891b2?style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases/tag/v0.8.0)
![GitHub repo size](https://img.shields.io/github/repo-size/0xAuro/NativeQuit?style=for-the-badge)
[![GitHub Issues](https://img.shields.io/github/issues/0xAuro/NativeQuit?style=for-the-badge)](https://github.com/0xAuro/NativeQuit/issues)

[![GitHub License](https://img.shields.io/github/license/0xAuro/NativeQuit?label=License&style=for-the-badge&logo=gnu&logoColor=white)](https://github.com/0xAuro/NativeQuit/blob/main/LICENSE)
[![Rust 1.100.1](https://img.shields.io/badge/Rust-1.100.1-orange?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/0xAuro/NativeQuit/blob/main/rust-toolchain.toml)
[![VISE plugin](https://img.shields.io/static/v1?label=VISE&message=plugin&labelColor=555555&color=8B5CF6&style=for-the-badge)](https://github.com/letilav0/VISE)

</div>

<p align="center">
  <a href="../../README.md">English</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <a href="README.it.md">Italiano</a> | <a href="README.es.md">Español</a> | <a href="README.pt.md">Português</a> | <a href="README.pl.md">Polski</a><br>
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <strong>Türkçe</strong>
</p>

## Kurulum

Windows 10 veya 11 x64 ve [VISE](https://github.com/letilav0/VISE) `v1.2.2+` (önerilen) ya da ABI 1.10 veya daha yenisi ile en az `v1.1.0+` gerektirir.

1. [Releases](https://github.com/0xAuro/NativeQuit/releases) sayfasından `NativeQuit-vX.Y.Z.zip` dosyasını indirin.
2. `NativeQuit.asi` ve `NativeQuit.ini` dosyalarını `plugins/` klasörüne çıkarın.
3. Oyunu başlatın ve Duraklatma Menüsünde **Oyundan çık** seçeneğini seçin ya da arka planları ve seçenekleri canlı olarak düzenlemek için Duraklatma Menüsü, VISE Plugins, Native Quit yolunu açın.

## Özellikler

### Kaydet ve çık

**Oyundan çık** seçildiğinde oyunun **Kaydet ve çık**, **Kaydetmeden çık** ve **İptal** düğmelerini içeren tam ekran çıkış uyarısı açılır.

- **Doğrulanmış otomatik kayıt.** **Kaydet ve çık**, bir otomatik kayıt başlatır ve kapatmadan önce VISE'in kaydın tamamlandığını onaylamasını bekler. Görev sırasında kayıt engelliyse oyun açık kalır ve sizi bilgilendirir.
- **Kaydetmeden çıkış onayı.** **Kaydetmeden çık**, hızlı bir **EVET** veya **HAYIR** onayı için çıkış ekranını karartır. Klasik uyarı için **Çıkmadan Önce Kaydet** seçeneğini kapatabilir veya anında kapatmak için **Onayı Atla** seçeneğini açabilirsiniz.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/pause-menu-entry.png" alt="Oyun içi Duraklatma Menüsünde Oyundan çık öğesi" width="100%"><br>
      <sub><b>Duraklatma Menüsü öğesi.</b> Oyundan çık düğmesini doğrudan Duraklatma Menüsüne, daha eski VISE sürümlerinde ise VISE Plugins içine ekler.</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/confirm-modal.jpg" alt="Kaydet ve çık, Kaydetmeden çık ve İptal düğmeleriyle tam ekran çıkış ekranı" width="100%"><br>
      <sub><b>Tam ekran Kaydet ve çık.</b> Oyunun uyarı ekranından kapatmadan önce kaydeder, kaydetmeden çıkar veya iptal eder.</sub>
    </td>
  </tr>
</table>
</div>

<p align="center">
  <img src="../../assets/quit-without-saving-confirm.jpg" alt="Alt kısmında Kaydetmeden çık onay çubuğu bulunan karartılmış çıkış uyarısı" width="100%"><br>
  <sub><b>Kaydetmeden çıkış onayı.</b> Kaydetmeden çık seçildiğinde uyarı ekranı kararır ve canlı kontrolcü veya klavye düğme simgeleriyle ikinci bir onay istenir.</sub>
</p>

> [!IMPORTANT]
> Kaydet ve çık, oyunu kapatmadan önce VISE'in otomatik kayıt yazımını onaylamasını bekler. Kayıt yazımı takibi bulunmayan desteklenmeyen VISE sürümlerinde, kaydedilmemiş ilerlemeyi riske atmak yerine çıkışı durdurur.

---

### Çıkış arka planları ve canlı önizleme

NativeQuit, etkin havuz bitene kadar tekrar etmeden 20 oyun arka planı arasında döner veya tek bir sabit arka planı sabitler. Ayarlarda herhangi bir arka planın üzerine gelindiğinde yerel oyun dosyalarınızdan çözülen canlı bir önizleme gösterilir; bu depo hiçbir oyun dokusu içermez.

1. Dikenli Tel Çit (Pembe)
2. Palmiyeler (Pembe)
3. Topuklu ve Banknotlar (Pembe)
4. Havuz ve Flamingo Simit (Mavi)
5. Topuklu ve Martini (Mavi)
6. Flamingolar (Mavi)
7. Lüks Yat
8. Süper Otomobil
9. Şehir Silüeti
10. Plaj Şemsiyeleri
11. Kuş Bakışı Plaj
12. Deniz Uçağı
13. Art Deco Otel
14. Martini ve Güneş Gözlüğü
15. Tabanca ve Mermiler
16. Bataklık Sazlığı
17. Palmiyeler (Mor)
18. Palmiye Korusu (Mor)
19. Palmiye Yaprakları
20. Havuz Merdiveni (Mavi)

---

### Giriş, diller ve kapatma

- **Her tür giriş cihazı.** Xbox, PlayStation, Nintendo Switch kontrolcüleri, klavye ve fare ile aynı anda çalışır ve uyumlu düğme simgeleri gösterir.
- **Temiz çıkış.** Arka planda takılı işlem bırakmadan Alt+F4 gibi oyunu kapatır, Frame Generation yer paylaşımlarıyla uyumludur ve tam ekran uyarılar kapalı ya da kullanılamaz durumdaysa çizilmiş bir panele geçer.
- **13 dil.** Oyun dilini otomatik olarak izler veya elle seçilebilir: İngilizce, Fransızca, Almanca, İtalyanca, İspanyolca, Portekizce, Lehçe, Rusça, Korece, Japonca, Basitleştirilmiş Çince, Geleneksel Çince ve Türkçe.
- **Güncelleme uyarıları.** Yeni bir NativeQuit veya VISE sürümü çıktığında isteğe bağlı başlangıç bildirimleri gösterir.

## Oyun içi ayarlar

VISE `v1.2.2+` üzerinde tüm seçenekler Duraklatma Menüsü, VISE Plugins, Native Quit altındaki 3 sekmede yer alır. Değişiklikler anında uygulanır ve `NativeQuit.ini` dosyasına kaydedilir.

| Sekme | Seçenekler |
| :--- | :--- |
| Çıkış ve Uyarı | Çıkmadan Önce Kaydet, Onayı Atla, Yerel Tam Ekran Uyarı, Rastgele Uyarı Arka Planı, Uyarı Arka Planı |
| Arka Planlar | 20 adlı arka planın her birini üzerine gelindiğinde canlı önizleme kartıyla rastgele döngüye ekler veya çıkarır |
| Seçenekler | Dil, Güncellemeleri Denetle, Eski VISE Uyarısı |

> [!NOTE]
> `NativeQuit.ini` dosyasındaki elle yapılan değişiklikler de oyun çalışırken anında yeniden yüklenir. Tüm anahtarlar [NativeQuit.ini.example](../../NativeQuit.ini.example) dosyasında listelenmiştir. Günlükler eklentinin yanındaki `NativeQuit.log` dosyasına yazılır.

## Sürümler

Tam sürüm geçmişi için [CHANGELOG.md](../../CHANGELOG.md) dosyasına bakın.

## Kaynaktan derleme ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

[`rust-toolchain.toml`](../../rust-toolchain.toml) üzerinden [Rust](https://www.rust-lang.org/) gerektirir.

```powershell
git clone https://github.com/0xAuro/NativeQuit.git
cd NativeQuit
cargo build --release --locked
```

`target\release\NativeQuit.dll` dosyasını `NativeQuit.asi` olarak yeniden adlandırın, `NativeQuit.ini.example` dosyasını `NativeQuit.ini` olarak kopyalayın ve her ikisini de `plugins/` klasörüne yerleştirin.

## Emeği Geçenler

NativeQuit şu açık kaynak projelerin üzerine inşa edilmiştir:

- NativeQuit geliştirme, Duraklatma Menüsü arayüzü ve yerelleştirme: [@0xAuro](https://github.com/0xAuro).
- [VISE](https://github.com/letilav0/VISE) (MIT) — ana eklenti yükleyici ve GameUI sayfa API'si (bkz. [THIRD-PARTY.txt](../../THIRD-PARTY.txt)).
- [bcpack-rs](https://github.com/Ahmet-Dedeler/bcpack-rs) (Ahmet Dedeler, MIT OR Apache-2.0) — çalışma zamanı Gfx10 detiling ve BC7/BC1 doku önizleme çözme (bkz. [THIRD-PARTY.txt](../../THIRD-PARTY.txt)).
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Public Domain), [@thyaguster](https://github.com/thyaguster) (MIT) aracılığıyla uyarlandı — kontrolcü ve klavye simgeleri.

## Lisans

GPL-3.0-or-later. Oyunun hak sahibiyle bağlantılı değildir. Bu depo hiçbir oyun dosyası, varlık, kayıt veya tescilli SDK ikili dosyası içermez. Bkz. [LICENSE](../../LICENSE).

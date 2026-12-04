<p align="center"><img src="assets/icon.png" width="200" alt="DXCC Explorer logosu"></p>

<p align="center"><a href="README.md">English</a> · <b>Türkçe</b></p>

# DXCC Explorer

Radyo amatörleri için açık kaynak DXCC atlası; Rust (egui) ile yazıldı. TA4SO.

![Most Wanted katmanı, sıralamaya göre liste ve Bouvet kartı](docs/most-wanted.png)

| QO-100 DXCC katmanı | Atlas teması, kıtalar |
|---|---|
| ![QO-100 DXCC katmanı](docs/qo100.png) | ![Atlas teması](docs/atlas.png) |

- Güncel 340 DXCC ülkesinin tamamı: ön ek, kıta, CQ/ITU bölgesi, konum ve UTC farkı
- Yakınlaştırılıp kaydırılabilen dünya haritası (fare tekerleği / sürükleme / çift tıklama), internetsiz çalışır
- Kendi ADIF kütüğünüzü yükleyip çalışılan / onaylı (LoTW ya da kâğıt QSL) / eksik ülkeleri görün;
  tüm modlar için ya da CW, SSB (fonik: SSB, AM, FM, dijital ses) ve dijital modlar için ayrı ayrı
- Harita katmanları: durumum, Most Wanted, kıtalar, CQ bölgeleri, **QO-100 DXCC**
- QO-100 DXCC katmanı: QO-100 uydusu üzerinden ulaşılabilen 208 ülke
  ([QO-100 Dx Club](https://qo100dx.club/dxcc-entities) listesi) ve kulübe göre ilk/son QSO tarihleri;
  kütük yüklüyse kendi QO-100 durumunuz (`SAT_NAME` QO-100 olan ya da 13 cm'de `PROP_MODE` SAT olan QSO'lar)
- Dört renk teması: Gece haritası, Atlas, Pano, Most Wanted (kehribar)
- Her ülke için İngilizce ve Türkçe kısa Wikipedia özeti; programın içinde, internetsiz okunur, makale bağlantısıyla
  (17 ülkenin Türkçe makalesi yok; bunların özeti İngilizceden çevrildi ve kartta öyle belirtiliyor)
- Her ülkenin bayrağı (Wikimedia Commons); tartışmalı bölgelerin (Spratly, Scarborough Resifi, Batı Sahra) bayrağı yok
- İngilizce arayüz, Türkçe dahil; yeniden derlemeden başka diller eklenebilir
- Club Log **Most Wanted** sırası (harita katmanı, sıraya göre liste, ülke kartında sıra),
  her ülke için yıllara göre QSO sayısı ve son aktivasyon yılı

### Club Log

Club Log verileri için **kendi** Club Log API token'ınız (Club Log › Settings › API) ve çağrı
işaretiniz gerekir; ikisi de Ayarlar'a girilir. Program yalnızca Club Log'un güncel REST
API'sini (`/api/v1/most-wanted`, `/api/v1/dxcc/activity`) kullanır ve kurallarına uyar:

- her istek `User-Agent: DXCC-Explorer/<sürüm> (<çağrı işaretiniz>)` taşır
- token, ayar dosyasında değil sistemin kimlik bilgisi deposunda tutulur (Windows Kimlik Bilgileri
  Yöneticisi, macOS Anahtar Zinciri, Linux'ta GNOME Anahtarlık / KWallet); programın içinde token yoktur
- veriler yaklaşık ayda bir sizin bilgisayarınıza indirilip orada saklanır; programla birlikte dağıtılmaz
- HTTP 429'dan sonra program `Retry-After` süresinin tamamını bekler; 401/403/404/409/422'den sonra
  çağrı işaretini ya da token'ı değiştirene kadar isteği yeniden göndermez

## İndirme

Çalışmaya hazır programlar [Releases](../../releases) sayfasında:

| Sistem | Dosya |
|---|---|
| Windows 10/11, 64 bit | `DXCC-Explorer-<sürüm>-windows-x64.zip` |
| Windows, 32 bit | `DXCC-Explorer-<sürüm>-windows-x86.zip` |
| Linux, 64 bit (glibc 2.35+) | `DXCC-Explorer-<sürüm>-linux-x64.tar.gz` |
| Linux, 32 bit (glibc 2.35+) | `DXCC-Explorer-<sürüm>-linux-x86.tar.gz` |

Arşivi açın ve `dxcc-explorer.exe` (Windows) ya da `./dxcc-explorer` (Linux; menü kaydı için
`INSTALL-linux.txt`) dosyasını çalıştırın. Bütün veriler programın içinde; kurulum gerekmez.
Windows programları kod imzalı olmadığından SmartScreen bir kez sorabilir
("Ek bilgi" › "Yine de çalıştır").

## Kaynaktan derleme

```
cargo run --release
cargo run --release -- kütük/yolu.adi     # bir kütüğü doğrudan aç
```

## Ayar klasörü

Ayarlar ve Club Log önbelleği `%APPDATA%\dxcc-explorer\data` (Windows) ya da
`~/.local/share/dxcc-explorer` (Linux) klasöründe tutulur. `DXCC_EXPLORER_DATA` ortam
değişkenine başka bir klasör verirseniz program orada ayrı bir profil kullanır; örneğin USB
bellekte taşınabilir bir kopya için.

## Dil ekleme

`locales/en.toml` dosyasını `<kod>.toml` adıyla kopyalayın (örneğin `de.toml`), değerleri çevirin
ve programın yanındaki bir `locales` klasörüne koyun. Bir sonraki açılışta dil menüsünde görünür.
Eksik anahtarlar İngilizce gösterilir.

## Veriler

`data/` klasörü `tools/build_data.py` ile şu kaynaklardan üretilir:

- **Natural Earth** 1:50m ülke sınırları — kamu malı (naturalearthdata.com)
- **AD1C country files** (`cty.csv`) — country-files.com, Jim Reisert AD1C

- **Wikipedia** özetleri — CC BY-SA 4.0, her biri makale bağlantısıyla; **Wikidata** adları — CC0.
  İngilizce özetlerin Türkçe çevirileri (`tools/translations_tr.json`) de CC BY-SA 4.0 lisanslıdır
- **QO-100 Dx Club** DXCC listesi (https://qo100dx.club/dxcc-entities);
  `python tools/fetch_qo100.py` ile `data/qo100.json` olarak tazelenir
- **Wikimedia Commons** bayrakları — çoğu kamu malı; her bayrağın lisansı ve dosya sayfası
  `data/flags.json` dosyasında ve ülke kartında. Wikidata'dan farklı seçimler `tools/flag_overrides.json` dosyasında

```
python tools/build_data.py <indirme klasörü> data
python tools/fetch_wiki.py resolve    # ülke -> makale (gerekirse tools/wiki_overrides.json düzeltin)
python tools/fetch_wiki.py fetch      # data/summaries.json yazar
python tools/fetch_extra.py fill      # eksik Türkçe özetler + çeviriler
python tools/fetch_extra.py flags     # data/flags.bin ve data/flags.json yazar
```

## Lisans

GPL-3.0-or-later (bkz. `LICENSE`). Programla gelen veriler kendi lisanslarını korur (yukarıdaki
Veriler bölümü). Logo `assets/` klasöründe; `tools/make_icon.ps1` program simgelerini ondan üretir.

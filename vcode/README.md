# vcode

محرر أكواد أصلي (Native) لنظام ويندوز، مكتوب بالكامل بلغة **Rust** باستخدام مكتبات حرة ومفتوحة المصدر.

> واجهة المستخدم بالإنجليزية لأن `egui` لا يدعم تشكيل النص العربي أو الاتجاه من اليمين إلى اليسار بشكل كامل بعد.

---

## المزايا

- محرر متعدد التبويبات مع مؤشر تعديل وحفظ تلقائي للجلسة.
- تمييز صياغة (Syntax Highlighting) عبر `syntect` لأكثر من 100 لغة (Rust, Python, JavaScript, TypeScript, C/C++, CSS, HTML, JSON, YAML, ...).
- أرقام أسطر، إبراز السطر الحالي، والتفاف الكلمات (Word Wrap).
- بحث واستبدال مع خيارات: مطابقة حالة الأحرف، الكلمة الكاملة، السابق/التالي، واستبدال الكل.
- مستكشف مجلدات مع طي/فتح المجلدات وإخفاء الملفات المخفية.
- ثماني سمات لونية (Dark و Light).
- اختصارات لوحة مفاتيح شاملة.
- سحب وإفلات الملفات والمجلدات داخل النافذة.
- فتح ملف أو مجلد من سطر الأوامر: `vcode path\to\file`.
- قائمة الملفات الأخيرة واستعادة الجلسة السابقة.
- أيقونة التطبيق تُولَّد وقت التشغيل، بدون ملفات موارد خارجية.
- الإعدادات محفوظة في `%APPDATA%\vcode\settings.json`.
- مثبّت ويندوز مخصص وخفيف، بدون IIS أو خدمات خلفية.

---

## المتطلبات

- Rust (stable) مع أداة البناء **GNU** لنظام ويندوز:
  `stable-x86_64-pc-windows-gnu`
- سلسلة أدوات MinGW (مثل WinLibs) متاحة على `PATH`.
- لا يحتاج التطبيق إلى أي مكتبات وقت التشغيل الخارجية بعد البناء.

---

## البناء والتشغيل

```bat
build.bat
run.bat
```

أو يدوياً:

```bat
cargo build --release
target\release\vcode.exe
```

يمكن تمرير مسار ملف أو مجلد مباشرة:

```bat
target\release\vcode.exe D:\projects\demo\src\main.rs
target\release\vcode.exe D:\projects\demo
```

### إنشاء المثبّت

```bat
build-installer.bat
```

سيتم إنشاء:

- `target\release\vcode.exe` — النسخة المحمولة (Portable).
- `target\release\vcode-setup.exe` — المثبّت المخصص.

شغّل `vcode-setup.exe` ثم اضغط **Install**. المثبّت:

- ينسخ التطبيق إلى `%LOCALAPPDATA%\Programs\vcode`.
- ينشئ اختصاراً في قائمة ابدأ وعلى سطح المكتب.
- يسجّل إدخال إزالة التثبيت في «التطبيقات والمزايا» في ويندوز.
- لا يحتاج إلى IIS أو أي خدمة خلفية، وهو سريع وبدون خطوات معقّدة.

خيارات سطر الأوامر:

```bat
vcode-setup.exe /S
vcode-setup.exe /uninstall
vcode-setup.exe /uninstall /S
```

الإزالة لا تحذف إعداداتك في `%APPDATA%\vcode`.

> الملف غير موقّع رقمياً، لذا قد يعرض Windows SmartScreen تحذيراً عند أول تشغيل. اختر «More info» ثم «Run anyway».

### الاختبارات

```bat
cargo test
```

---

## الاختصارات

| الاختصار | الوظيفة |
| --- | --- |
| `Ctrl+N` | ملف جديد |
| `Ctrl+O` | فتح ملف |
| `Ctrl+Shift+O` | فتح مجلد |
| `Ctrl+S` | حفظ |
| `Ctrl+Shift+S` | حفظ باسم |
| `Ctrl+Alt+S` | حفظ الكل |
| `Ctrl+W` | إغلاق التبويب |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | التبويب التالي / السابق |
| `Ctrl+F` | بحث |
| `Ctrl+H` | بحث واستبدال |
| `F3` / `Shift+F3` | النتيجة التالية / السابقة |
| `Ctrl+G` | الانتقال إلى سطر |
| `Ctrl+B` | إظهار/إخفاء المستكشف |
| `Alt+Z` | التفاف الكلمات |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | تكبير / تصغير / إعادة ضبط الخط |
| `Ctrl+/` | تعليق/إلغاء تعليق الأسطر |
| `Ctrl+D` | تكرار السطر |
| `Ctrl+Shift+K` | حذف السطر |
| `Alt+Up` / `Alt+Down` | تحريك السطر لأعلى/لأسفل |

---

## بنية المشروع

| الملف | الوظيفة |
| --- | --- |
| `src/main.rs` | نقطة الدخول، إنشاء النافذة، ومعالجة وسائط سطر الأوامر |
| `src/icon.rs` | توليد أيقونة التطبيق والمثبّت وقت التشغيل |
| `src/app.rs` | الواجهة الرئيسية، القوائم، الاختصارات، الحوارات، وإدارة الإجراءات |
| `src/editor.rs` | تمثيل التبويب، أسطر النص، مواضع البايت/الحرف، والحفظ |
| `src/highlight.rs` | تمييز الصياغة عبر `syntect` وذاكرة التخطيط المؤقتة |
| `src/find.rs` | البحث والاستبدال والتنقل بين النتائج |
| `src/explorer.rs` | شجرة المجلدات وتصفية الملفات المخفية |
| `src/theme.rs` | تعريف السمات الثماني وتطبيقها على `egui` |
| `src/config.rs` | الإعدادات والملفات الأخيرة والجلسة |
| `src/bin/vcode-setup.rs` | المثبّت المخصص: التثبيت والإزالة والاختصارات وسجل ويندوز |

---

## الترخيص

MIT — راجع ملف `LICENSE`.

---

## English

**vcode** is a fast, simple, native code editor for Windows written in Rust with free and open-source libraries (`eframe`/`egui`, `syntect`, `rfd`, `serde`, `arboard`).

Features include tabs, syntax highlighting for 100+ languages, line numbers, find & replace, a folder explorer, eight themes, session restore, drag & drop, and command-line file/folder opening.

Build with `build.bat` (or `cargo build --release`) and run `target\release\vcode.exe`. The release binary is self-contained.

## Installer

Build the portable editor and the installer with:

```bat
build-installer.bat
```

Outputs:

- `target\release\vcode.exe` — portable app.
- `target\release\vcode-setup.exe` — custom installer.

The installer copies vcode to `%LOCALAPPDATA%\Programs\vcode`, creates Start Menu and Desktop shortcuts, and registers a per-user uninstall entry. It uses only Windows built-ins (no IIS, no background service). Silent switches: `/S`, `/uninstall`, `/uninstall /S`. Uninstalling keeps your settings in `%APPDATA%\vcode`.

The binaries are unsigned, so Windows SmartScreen may ask for confirmation on first run.

Settings live in `%APPDATA%\vcode\settings.json`.

Licensed under MIT.

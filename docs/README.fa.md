<div dir="rtl">

# دیجی‌ترون

<img src="../res/branding/digithrone-mark.png" width="112" height="112" alt="نشان دیجی‌ترون">

دیجی‌ترون پروژه‌ای برای توسعهٔ کلاینت دسکتاپ [Throne](https://github.com/throneproj/Throne)
با تمرکز بر ویندوز است. مخزن با کد کامل نسخهٔ [Throne 1.4.6](https://github.com/throneproj/Throne/releases/tag/1.4.6)
شروع شده و مجوز [GPL-3.0](../LICENSE) را حفظ می‌کند.

## وضعیت پروژه

کد پایه از پروفایل‌ها و اشتراک‌ها، Shadowsocks و دو حالت System Proxy و TUN
پشتیبانی می‌کند. رابط DigiThrone با طراحی الهام‌گرفته از Shadcn (سطوح zinc و
رنگ اصلی rose) در دو حالت تیره و روشن ارائه می‌شود و کلیدهای تغییر حالت تیره/روشن
و تغییر زبان فارسی/انگلیسی در هدر قرار دارند.

اولویت توسعه، آزمودن مسیر مستقیم IPها و دامنه‌های ایران،
دسترسی شبکهٔ محلی و رفتار DNS در پروفایل‌های Raw در ویندوز است. نتیجهٔ هر
حالت پس از آزمون واقعی ثبت می‌شود.

تفکیک ترافیک برنامه‌ها (Split Tunneling) از دکمهٔ «تفکیک» در نوار اتصال یا
منوهای «مسیریابی» و «ابزارها» در دسترس است. در حالت TUN می‌توانید فقط
برنامه‌های انتخابی را از VPN عبور دهید، یا بگذارید برنامه‌های انتخابی از تونل
خارج شوند و بقیه از VPN استفاده کنند. برنامه‌ها را می‌توان از میان برنامه‌های
در حال اجرا، با انتخاب فایل `.exe`، یا از پیش‌تنظیم‌های سریع Discord، Telegram،
Chrome و Steam افزود.

## دریافت و مشارکت

- برای نصب روی ویندوز x64، فایل `DigiThrone-Setup-x64.exe` (یا نسخهٔ قابل‌حمل
  `DigiThrone-Windows-x64.zip`) را از
  [صفحهٔ انتشار پروژه](https://github.com/Digitalvps-Ir/Digithrone/releases)
  بگیرید. نسخهٔ ویندوز در هر اجرا توسط CI ساخته، نصب و آزمایش می‌شود.
- برای توسعه، [راهنمای بیلد](BUILD.md) و
  [برنامهٔ تست ایزولهٔ ویندوز](WINDOWS-VALIDATION.md) را بخوانید.
- نسخهٔ آزمایشی ویندوز x64 را می‌توان از خروجی یک
  [بیلد موفق در GitHub Actions](https://github.com/Digitalvps-Ir/Digithrone/actions/workflows/windows-preview.yml)
  دریافت کرد.
- برای گزارش خطا، حالت اتصال، نسخه و نتیجهٔ مشاهده‌شده را در
  [فرم گزارش](https://github.com/Digitalvps-Ir/Digithrone/issues/new/choose)
  ثبت کنید. لینک اشتراک، کلیدها و آدرس‌های خصوصی را از پیوست‌ها حذف کنید.

[English](../README.md) · [منشأ کد و مجوز](UPSTREAM.md) · [مشارکت](../CONTRIBUTING.md)

</div>

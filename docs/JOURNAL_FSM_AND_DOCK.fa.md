<div dir="rtl">

# ماشین حالت ژورنال (FSM)، ریل ۳تکه و نوتیفیکیشن کشویی

[English](./JOURNAL_FSM_AND_DOCK.md) · **فارسی**

## کلیدهای پیش‌فرض کیبوردی (`quick-journal`)

- `1` = **Sell**، `2` = **Buy**
- ستاپ‌های داینامیک: `Q` (`multi`)، `W` (`multi`)، `E` (`exclusive`)، `R` (`exclusive`) — قابل اضافه/حذف/تغییر رنگ و کلید!
- `A` = **TP**، `S` = **SL**، `D` = **BE**
- `Enter` = **ثبت معامله**، `Esc` = **ریست**

</div>

```mermaid
stateDiagram-v2
  [*] --> L0
  L0: L0 EMPTY (all 3 rail segments blank)
  L1: L1 DIR (seg 1 colored)
  L2: L2 SETUP (seg 1+2 colored)
  L3: L3 RESULT (seg 1+2+3 colored)

  L0 --> L1: 1 (Sell) / 2 (Buy)
  L1 --> L1: switch 1 <-> 2 (in-level edit)
  L1 --> L0: same dir OR A/S/D (skip) OR Enter
  L1 --> L2: Setup key (Q/W/E/R+)
  L2 --> L2: Setup toggle / Last Decision Wins
  L2 --> L1: last setup toggled off
  L2 --> L3: A (TP) / S (SL) / D (BE)
  L2 --> L0: 1/2 (back-step) OR Enter (skip)
  L3 --> L3: switch A <-> S <-> D (in-level edit)
  L3 --> L2: same result toggled off
  L3 --> L0: Enter (COMMIT + sibling toast!) OR 1/2 OR Setup (back-step)
```

<div dir="rtl">

## قانون ستاپ‌های ترکیبی `multi` و `exclusive` (آخرین تصمیم برنده است)

- چند ستاپ **`multi`** همزمان روشن می‌مانند و خانه دوم ریل زیر داک را به نوارهای مساوی رنگی تقسیم می‌کنند.
- زدن یک ستاپ **`exclusive`** تمام ستاپ‌های متناقض قبلی را پاک می‌کند.
- زدن یک ستاپ **`multi`** وقتی `exclusive` فعال است، ابتدا `exclusive` را پاک می‌کند.

## بلوک نوتیفیکیشن سیبلینگ (`dock-toast`)

- پنجره مستقل غیرمتمرکز و click-through (`WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW`) زیر داک.
- همراه با جابه‌جایی، تغییر اندازه و تغییر DPI داک **به‌صورت همگام** حرکت می‌کند.
- فقط نام رنگی انتخاب‌ها را نمایش می‌دهد (مثل `Buy · OB · TP`) — بدون عدد، بدون نام کلید و بدون پیشوند `Setup:` — حدود `2s` نگه می‌دارد و به بالا جمع می‌شود.

</div>

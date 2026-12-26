# Paper Trader (`paper-trader`)

Simulated trading plugin (`trader@1`) for MT5TickDesk.

> **Important Safety Notice:** Always run MT5TickDesk on a **MetaQuotes Demo** account when using trading features — never attach to a real account. `MT5TickDesk.mq5` contains **zero `OrderSend` calls**; all simulation executes locally, and order placement automatically locks if `ACCOUNT_TRADE_MODE` reports `"real"`.

## Features
- **Selectable Trade Bar Mode:** `canvas` (single-surface ARGB `OBJ_BITMAP_LABEL` inside MT5 chart) or `webview` (compact FocusBar buttons).
- **Spread & Commission:** Raw Bid/Ask (safe on `0`-spread ticks) or custom fixed spread override (points) + round-turn commission per lot.
- **Native Chart Objects:** Entry/Exit arrows (`OBJ_ARROW_BUY`/`SELL`) and selectable draggable SL/TP lines (`chart.objectDragged`).
- **Safe Rewind:** Removes positions opened after a rewind target cleanly.

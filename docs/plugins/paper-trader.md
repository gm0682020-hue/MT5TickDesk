# `paper-trader` — Simulated Trading (`trader@1`)

- **License:** MIT (`official-plugins/paper-trader/LICENSE`)
- **Version:** `1.0.0` · **API:** `2.1` (`Kernel v4` sockets)
- **Provides:** `trader@1` · **Injects:** `snap@1?`
- **Permissions:** `data:read`, `time:read`, `trade:sim`, `chart:draw`, `scene:render`, `chart:telemetry`, `symbol:spec`, `account:read`, `storage:own`, `ui:slots`, `hotkey:register`, `service:provide`

> **MetaQuotes Demo Only:** Always attach `MT5TickDesk` to a **MetaQuotes Demo** account when enabling trading features. `MT5TickDesk.mq5` contains **zero `OrderSend` calls** (`OrderSend = 0`). Order placement automatically fails closed if `accountInfo()` is missing or reports `trade_mode !== "demo"`.

## Architecture & Capabilities
- **Selectable Trade Bar Mode:** `canvas` (single-surface ARGB `OBJ_BITMAP_LABEL` inside MT5 chart) or `webview` (compact FocusBar buttons).
- **Execution Pricing:** Raw historical Bid/Ask (safe on `0`-spread ticks) or user-defined fixed spread override (points) plus round-turn commission per lot.
- **Native Chart Interaction:** Draws entry/exit arrows and draggable SL/TP lines routed via `chart.objectDragged` / `chart.objectDeleted` with `generation_id` cleanup.
- **Replay Safety:** Evaluates SL/TP hits per `tick.batch`, rolls back positions cleanly on `after.seek` rewinds, and integrates with `session.collect` / `session.restore`.

Source & README: [`official-plugins/paper-trader/`](../../official-plugins/paper-trader/README.md)

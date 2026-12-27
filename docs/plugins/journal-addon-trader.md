# `journal-addon-trader` — Journal & Paper Trader Bridge

- **License:** MIT (`official-plugins/journal-addon-trader/LICENSE`)
- **Version:** `1.0.0` · **API:** `2.1` (`Kernel v4` sockets)
- **Extends:** `quick-journal` · **Injects:** `journal@1?`, `trader@1?`
- **Permissions:** `data:read`, `storage:own`, `ui:slots`
- **Export Buckets:** `manual`, `simulated`, `all` (via `export.collect` filter pipeline)

## Architecture & Capabilities
- Uses `"extends": ["quick-journal"]` so `quick-journal` loads first without modifying a single line of the parent plugin.
- Tags every trade record with `origin`: `manual`, `simulated`, or `hybrid` (alongside `symbol`, net PnL, and non-colliding `seq`).
- Adds a toggle in **Settings** (`Show Setup Tagging on Chart`) so users can keep setup tagging strictly inside the Journal window when desired.
- Contributes 3-way export buckets (`manualTrades`, `simulatedTrades`, `masterTrades`) via the `export.collect` filter pipeline.

Source & README: [`official-plugins/journal-addon-trader/`](../../official-plugins/journal-addon-trader/README.md)

# Contributing to MT5TickDesk

Thank you for helping improve **MT5TickDesk**! Everything outside pure lossless tick replay is intentionally built as a standalone plugin so the microkernel stays tiny, fast, and easy to audit.

## Ways to Contribute
1. **Report bugs or edge cases** using the GitHub Issue templates (include MT5 build, OS, plugin list, and steps to reproduce).
2. **Build a plugin** using `template-plugin/` and [docs/PLUGINS_TECHNICAL_GUIDE.md](./docs/PLUGINS_TECHNICAL_GUIDE.md).
3. **Improve the microkernel, MQL5 bridge, or docs** via focused pull requests.

## Development Setup

```powershell
# Frontend typecheck & build
npm --prefix ui ci
npm --prefix ui run lint
npm --prefix ui run build

# Rust workspace tests
cargo test --workspace

# Optional real-data tests (if local .ctf / simulator_ff_events.zip exist)
cargo test --workspace -- --ignored
```

## Non-Negotiable Guidelines
- **Clean-room only:** Never submit code, assets, or licensing bypasses copied from proprietary simulators.
- **No trading calls:** `MT5TickDesk.mq5` and `CleanReplayHelper.mq5` must never call `OrderSend`, `OrderCheck`, or touch broker account credentials.
- **Zero private plugin APIs:** Official and community plugins must use **only** the public Plugin SDK (`mt5tickdesk-sdk.d.ts` / [docs/SOCKETS.md](./docs/SOCKETS.md)).
- **RAM discipline:** Keep the idle core lightweight and respect the adaptive Memory Governor ceiling (`<= 1 GB` total; `32 MB` default per plugin, zero heavy charting libs inside the Focus Bar).
- **UI restraint:** Follow [docs/ui/DESIGN_SYSTEM.md](./docs/ui/DESIGN_SYSTEM.md) (flat Swiss monochrome, offline WOFF2 fonts, zero emojis, zero external CDNs).

## Summary
-

## Layer Touched
- [ ] Core Microkernel (`crates/core`, `crates/bridge`, `crates/plugins`)
- [ ] MQL5 Bridge (`mt5/`)
- [ ] Desktop Shell / UI (`src-tauri/`, `ui/`)
- [ ] Official Plugin (`official-plugins/<id>/`)
- [ ] Packaging / Docs

## Verification Checklist
- [ ] `npm --prefix ui run lint` and `npm --prefix ui run build` pass
- [ ] `cargo test --workspace` passes
- [ ] No `OrderSend`, credentials, or private plugin APIs introduced
- [ ] Follows `docs/ui/DESIGN_SYSTEM.md` (zero emojis / external CDNs / glowing pills)
- [ ] RAM stays `<= 300 MB`

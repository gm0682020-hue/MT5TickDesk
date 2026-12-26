# Journal FSM, 3-Segment Dock Rail & Sibling Toast

**English** · [فارسی](./JOURNAL_FSM_AND_DOCK.fa.md)

## Keyboard-First FSM (`quick-journal`)

Default bindings (fully customizable):
- `1` = **Sell**, `2` = **Buy**
- Dynamic Setups: `Q` (`multi`), `W` (`multi`), `E` (`exclusive`), `R` (`exclusive`) — add/remove/recolor/rekey live!
- `A` = **TP**, `S` = **SL**, `D` = **BE**
- `Enter` = **Save**, `Esc` = **Reset**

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

## Mixed `multi` + `exclusive` Rule ("Last Decision Wins")

- Multiple **`multi`** setups coexist and split Segment 2 into equal color slices.
- Selecting an **`exclusive`** setup clears all active `multi` / prior `exclusive` selections.
- Selecting a **`multi`** setup while an **`exclusive`** setup is active clears the `exclusive` setup first.

## Click-Through Sibling Notification Block (`dock-toast`)

- Native Win32 `WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW` sibling window positioned directly below the dock.
- Moves **synchronously** with dock drag, resize, collapse/expand, and DPI changes.
- Shows **pure colored words only** (e.g., `Buy · OB · TP`) — no numbers, no keybinds, no field prefixes — holds `~2s`, slides back up, and resets the 3-segment rail.

# Journal Add-On: Paper Trader Bridge (`journal-addon-trader`)

Official add-on extending `quick-journal` cleanly using `"extends": ["quick-journal"]` (zero patching of parent plugin code).

- Tags every record with `origin`: `manual`, `simulated`, or `hybrid`.
- Toggle `Show Setup Tagging on Chart` (turn OFF to require tagging inside the Journal window).
- Adds 3-way export buckets (`manualTrades`, `simulatedTrades`, `masterTrades`) via `export.collect`.

# zonks flow shape review

Open [index.html](index.html) in a browser. The app runs directly from the checkout, including its fonts, without a build or server.

Find a symbol by name or alias and select a candidate. The preview menu lets you compare the nine studies (A–C hand-drawn per symbol, D–F rules applied to the reference sketch, see `reshape.js`, G–I line weight and shadow effects on it) and the reference sketch while keeping your pick. You can revise or clear a pick at any time.

Picks are saved in this browser when local storage is available. **Export picks** downloads a JSON file with the base branch, catalog version and one entry per selected symbol. Partial reviews can be exported.

The catalog follows the flowchart shape names registered in `release/v0.1.3` and the icon and image forms selected by node metadata. Aliases share a pick. The reference sketches and example connectors are drawings for visual comparison. Production geometry, rendering support and routing are separate from this tool.

## Verify

With the playground’s Playwright dependency and Chromium installed, run `node --test tools/shape-review/review.test.cjs` from the repository root.

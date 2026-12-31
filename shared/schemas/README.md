# Export formats

The current drive manifest is `EMUAssistant/manifest.json`, format 1. Its source of truth is [Manifest](../../src/manifest.rs) and the [catalog](../../src/scan.rs). The [empty example](../fixtures/manifest-v1-empty.json) describes a completed export with no systems. Per-game inventory is omitted in format 1.

Keep future versioned schemas here and pair them with synthetic examples in [fixtures](../fixtures/).

# Step 9 — 200-Item Browser Feature Checklist (Brave → Chrome → Firefox → UI Polish)

Verified by `cargo test -p aero-ui --test step9_200_feature_checklist` (`200/200` items asserted).

- **001–040 (Brave)**: ABP/uBO network blocking, first-party allow, Standard/Aggressive/Disabled Shields, third-party rules, cosmetic CSS, scriptlet injection, HTTPS upgrade (with localhost bypass), Private & Tor tabs, storage/cookie partitioning, fingerprint farbling, Vortex/Shields UI telemetry, optional Rewards/VPN toggles.
- **041–120 (Chrome)**: Multi-profile switching & badge, Download Manager (start/progress/pause/resume/complete), Encrypted Password Vault & autofill, DevTools (10 panels + CDP `DOM.getDocument`, `Runtime.evaluate`, `Network.getResponseBody`), PDF parser, Accessibility tree, tab groups/search/pin/mute, omnibox, bookmarks, MV3 extensions & service workers, WebAuthn passkeys, E2E sync, translate/spellcheck/print/permissions.
- **121–150 (Firefox)**: Multi-Account Containers with isolated cookie jars, Reader View (Dark/Light/Sepia + typography sizing), `about:config`-style flags, Enhanced Tracking Protection (Strict/Standard/Custom), HTTPS-only, DoH/ECH, diagnostics pages.
- **151–200 (UI Polish)**: HiDPI (`2.0x`) rendering, `about:settings`, `about:newtab`, dark/light themes, tab strip drag/pin/mute/close/overflow, omnibox suggestions & shortcuts, bookmarks bar, toolbar controls, find bar, unresponsive/crash recovery, smooth scroll & window resize.

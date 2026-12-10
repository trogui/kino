# Live 60 fps Product Demo Example

A self-contained product launch demo showcasing what `kino` does natively in one workflow:

1. **Real browser capture at 60 fps** (`kino capture` + Playwright `mode: "step"` against the local [`app.html`](app.html) — no dev server required).
2. **Synced cursor, auto-zoom & chrome** (`window_frame`, `pointer` bound to captured `events.json`, `camera.follow` zooming onto real clicks).
3. **Flexbox layout + static checks** (`taffy` auto-sized pills and metric cards checked for overlaps/overflows in `<5 ms` with `kino check`).
4. **Multi-shot editing + procedural stereo audio** (`shots`, relative `@markers`, native transitions, built-in click/key/whoosh/chime SFX, and automatic loudness normalization).

## Run it

```sh
kino capture examples/product_demo/capture.json
kino check examples/product_demo/demo.kino.json
kino sheet examples/product_demo/demo.kino.json --frames 9 -o sheet.png
kino render examples/product_demo/demo.kino.json -o product_demo.mp4
```

`kino capture` opens `app.html`, interacts with the release desk (types a changelog note, toggles a switch, selects `100%`, and clicks **Promote**), and writes `captures/rollout.mp4` and `captures/events.json`. Then `kino render` composites the multi-shot video with synced cursor, camera zoom, callout pills, and stereo SFX in seconds on your local GPU.

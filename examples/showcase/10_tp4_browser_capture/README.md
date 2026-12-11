# TP-4 Browser Capture Example

Live 60 fps Playwright capture (`kino capture`) of a custom single-file step sequencer, framed in a `window_frame` with synced `pointer` clicks and `camera.follow` zoom.

```sh
kino capture examples/showcase/10_tp4_browser_capture/capture.json
kino check examples/showcase/10_tp4_browser_capture/scene.kino.json
kino render examples/showcase/10_tp4_browser_capture/scene.kino.json -o tp4_demo.mp4
```

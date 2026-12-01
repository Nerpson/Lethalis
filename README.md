# Lethalis GUI spike

Throwaway branch `spike/gui-cables`. It is not merged. The decision lives in
ADR-0005.

iced 0.14, embedded with iced_baseview 0.6 on wgpu, inside a thin nice-plug
editor. One knob eases with iced's `Animation`. Bezier cables are a custom
wgpu shader: the fragment alpha is `smoothstep` of the distance to the cursor,
so the cable fades out around the pointer. Radii are 24 px and 96 px logical,
multiplied by the viewport scale, and they grow while the knob is dragged.

```
cargo test -p lethalis-widgets
cargo run -p lethalis-plugin --bin lethalis-gui-spike
```

The headless fade test requests a software wgpu adapter (`force_fallback_adapter`).
On this machine that is lavapipe. If the loader would rather open a broken
hardware ICD, point it at lavapipe first:

```
export VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
export XDG_RUNTIME_DIR=/tmp/lethalis-xdg
```

Zoom buttons in the header are 100%, 150% and 200% on top of the system scale.
The status line shows the measured frame rate, the logical window size, the
system scale, and the present mode. iced_baseview 0.6 forces vsync off on
every OS so a present cannot block the host; iced_wgpu then uses
`AutoNoVsync` unless `ICED_PRESENT_MODE` is set. The 60 Hz poll is the frame
clock. Windows and macOS still need a real run.
